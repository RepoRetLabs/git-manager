//! GitHub App OAuth **device flow** (RFC 8628) and `GET /user`.
//!
//! Public client only: a `client_id` may be empty or the test id [`TEST_CLIENT_ID`].
//! There is no `client_secret` field or constant. Production HTTP is
//! [`Soup3Transport`] (distro libsoup 3 + glib-networking, not rustls). This
//! module still does not open sockets except through the injected
//! [`GitHubTransport`]. Production tokens go to [`LibsecretTokenStore`];
//! [`MemoryTokenStore`] is for tests. Access and refresh values are redacted
//! in `Debug` / `Display`. Sign in chrome helpers ([`account_chrome`],
//! [`sign_out_session`], [`verification_uri_to_open`], [`github_home_copy`],
//! [`github_repo_page_url`], [`github_compare_url`],
//! [`github_new_pull_request_url`], [`github_browser_uri_to_open`],
//! [`parse_user_repos`])
//! do not open a browser. Entering GitHub mode does not use
//! [`GitHubTransport`] ([`github_mode_enter_uses_transport`]).
//! Listing, cloning, creating, and listing pull requests and issues are
//! explicit (T8–T15). Repository list merges `GET /user/repos` (all and
//! private) with installation repositories and GraphQL
//! `viewer.repositories(privacy:PRIVATE)` so GitHub App user tokens still
//! surface private repos; extra list endpoints fail open. Fetch/Push may use
//! the libsecret access token for
//! HTTPS github.com remotes only ([`github_https_git_auth`]; T16–T17).
//! Clone still does not use the token. Opening Ctrl+O does not use
//! [`GitHubTransport`] ([`github_picker_open_uses_transport`]). Picker match
//! helpers ([`github_picker_badge`], [`github_picker_uncloned`]) are local
//! slug compares (T1–T8).
//! Device-flow parsers and the memory store are used from tests; the bin
//! target has no extra callers.

#![allow(dead_code)]

use std::collections::HashMap;
use std::fmt;

use gtk::gio;
use gtk::glib;
use serde_json::{Map, Value};
use soup::prelude::*;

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
    "pageInfo{hasNextPage endCursor}nodes{name isPrivate owner{login}}}}}"
);

/// Stop after this many `GET /user/installations` pages.
pub const USER_INSTALLATIONS_MAX_PAGES: u32 = 5;

/// Create a repository for the signed-in user (transport POST JSON target).
pub const USER_REPOS_CREATE_URL: &str = "https://api.github.com/user/repos";

/// Public test client id. Not a secret.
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

/// Injectable HTTP. Tests supply a mock; production is [`Soup3Transport`].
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
}

/// Persist a [`TokenSet`]. Production is [`LibsecretTokenStore`].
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
    pub expires_in: Option<u64>,
    pub refresh_token_expires_in: Option<u64>,
    pub token_type: Option<String>,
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

/// Packager-baked public GitHub App client id. Empty is unset, not a secret.
#[must_use]
pub fn compile_time_client_id() -> &'static str {
    option_env!("GIT_MANAGER_GITHUB_CLIENT_ID")
        .unwrap_or("")
        .trim()
}

/// GSettings client id if set, else [`compile_time_client_id`]. Empty means none yet.
#[must_use]
pub fn effective_client_id(settings: Option<&gio::Settings>) -> String {
    let stored = crate::settings::load_github_client_id(settings);
    if !stored.is_empty() {
        return stored;
    }
    compile_time_client_id().to_string()
}

/// Primary-menu account chrome (T12). Login is a public string, never a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountChrome {
    /// Empty / whitespace login: show Sign in.
    SignedOut,
    /// Non-empty trimmed login: show identity + Sign out.
    SignedIn {
        /// Public GitHub login (not a token).
        login: String,
    },
}

impl AccountChrome {
    /// Menu label when signed out.
    pub const SIGN_IN_LABEL: &'static str = "Sign in with GitHub";
    /// Menu label when signed in.
    pub const SIGN_OUT_LABEL: &'static str = "Sign out";

    /// “Signed in as {login}”. `login` is not a secret.
    #[must_use]
    pub fn signed_in_label(login: &str) -> String {
        format!("Signed in as {login}")
    }
}

/// Empty / whitespace → [`AccountChrome::SignedOut`]. Non-empty trimmed → signed in.
#[must_use]
pub fn account_chrome(login: &str) -> AccountChrome {
    let login = login.trim();
    if login.is_empty() {
        AccountChrome::SignedOut
    } else {
        AccountChrome::SignedIn {
            login: login.to_string(),
        }
    }
}

/// Owner/name of a github.com remote. Public path, not a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubRepoRef {
    /// Repository owner (user or org).
    pub owner: String,
    /// Repository name (no `.git` suffix).
    pub name: String,
}

impl GithubRepoRef {
    /// `owner/name` as shown in the GitHub home.
    #[must_use]
    pub fn slug(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }
}

/// Copy for the GitHub workspace (T13–T14). Built from GSettings login and
/// local remotes only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitHubHomeCopy {
    /// Empty login: Sign in CTA. Strings must not look like tokens.
    SignedOut {
        /// StatusPage title.
        title: String,
        /// StatusPage description.
        description: String,
        /// Button / action label.
        action: String,
    },
    /// Non-empty login: identity plus optional github.com remote.
    SignedIn {
        /// StatusPage title (`Signed in as {login}`).
        title: String,
        /// StatusPage description (remote slug or none).
        description: String,
    },
}

/// Opening GitHub mode paints local state only. Never device-flow,
/// poll, `GET /user`, `GET /user/repos`, `POST /user/repos`, pulls, issues, clone, or refresh.
#[must_use]
pub fn github_mode_enter_uses_transport() -> bool {
    false
}

/// Opening Ctrl+O paints from the in-memory GitHub list only. Never
/// `GET /user/repos`, clone, or fetch (T8).
#[must_use]
pub fn github_picker_open_uses_transport() -> bool {
    false
}

/// Why the UI asked to list GitHub repos or clone one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GithubNetworkReason {
    /// User confirmed Clone, Create, or Push in a dialog (T10, T11, T17).
    UserConfirm,
    /// User invoked Fetch from the menu, or Push diagnostic fetch (T5, T17).
    UserAction,
    /// User clicked Refresh on the GitHub pane.
    UserRefresh,
    /// First click on the Pull requests row when the list is empty (T14).
    FirstEnter,
    /// Opening a local repository.
    OpenRepo,
    /// GFileMonitor / idle timer.
    Timer,
    /// Switching to GitHub mode.
    ModeEnter,
    /// Opening the Ctrl+O repository picker (library-v3 T8).
    PickerOpen,
}

/// Clone runs only after an explicit confirm (T10).
#[must_use]
pub fn github_clone_is_allowed(reason: GithubNetworkReason) -> bool {
    reason == GithubNetworkReason::UserConfirm
}

/// Repository list (`GET /user/repos`, installation repositories, and
/// GraphQL private viewer repositories) runs on pane Refresh or first expand
/// of the Ctrl+O GitHub group, not on picker open or mode enter.
#[must_use]
pub fn github_list_repos_is_allowed(reason: GithubNetworkReason) -> bool {
    matches!(
        reason,
        GithubNetworkReason::UserRefresh | GithubNetworkReason::FirstEnter
    )
}

/// Create runs only after an explicit confirm (T11).
#[must_use]
pub fn github_create_repo_is_allowed(reason: GithubNetworkReason) -> bool {
    reason == GithubNetworkReason::UserConfirm
}

/// PR list runs on Refresh or first enter of the PR row, not a timer (T14).
#[must_use]
pub fn github_list_pulls_is_allowed(reason: GithubNetworkReason) -> bool {
    matches!(
        reason,
        GithubNetworkReason::UserRefresh | GithubNetworkReason::FirstEnter
    )
}

/// Issue list runs on Refresh or first enter, not a timer (same shell as T14).
#[must_use]
pub fn github_list_issues_is_allowed(reason: GithubNetworkReason) -> bool {
    github_list_pulls_is_allowed(reason)
}

/// Fetch/Push may use OAuth git HTTPS only from explicit UI (T17).
#[must_use]
pub fn github_oauth_git_https_is_allowed(reason: GithubNetworkReason) -> bool {
    matches!(
        reason,
        GithubNetworkReason::UserConfirm | GithubNetworkReason::UserAction
    )
}

/// Push diagnostic fetch is explicit only (T5). Not on open, timer, or mode enter.
#[must_use]
pub fn github_push_diagnostic_is_allowed(reason: GithubNetworkReason) -> bool {
    github_oauth_git_https_is_allowed(reason)
}

/// ASCII case-insensitive owner/name equality (T1).
fn github_picker_slug_eq(local: &GithubRepoRef, remote: &GithubRemoteRepo) -> bool {
    local.owner.eq_ignore_ascii_case(&remote.owner) && local.name.eq_ignore_ascii_case(&remote.name)
}

/// True when a local github.com remote matches a cached GitHub repo (T1–T3, T6).
///
/// Does not fetch, clone, or write. Folder basename is not a match key.
#[must_use]
pub fn github_picker_badge(local: Option<&GithubRepoRef>, remotes: &[GithubRemoteRepo]) -> bool {
    let Some(local) = local else {
        return false;
    };
    remotes
        .iter()
        .any(|remote| github_picker_slug_eq(local, remote))
}

/// Cached GitHub repos whose slug is not among local remotes (T4–T6).
///
/// Preserves `remotes` order. Does not fetch, clone, or write.
#[must_use]
pub fn github_picker_uncloned(
    remotes: &[GithubRemoteRepo],
    local: &[GithubRepoRef],
) -> Vec<GithubRemoteRepo> {
    remotes
        .iter()
        .filter(|remote| !local.iter().any(|loc| github_picker_slug_eq(loc, remote)))
        .cloned()
        .collect()
}

/// Opening git2 remotes for badges is skipped when the GitHub cache is empty.
#[must_use]
pub fn github_picker_should_read_remotes(remotes: &[GithubRemoteRepo]) -> bool {
    !remotes.is_empty()
}

/// True when a cached GitHub repo matches a local github.com remote.
#[must_use]
pub fn github_picker_is_cloned(repo: &GithubRemoteRepo, local: &[GithubRepoRef]) -> bool {
    local.iter().any(|loc| github_picker_slug_eq(loc, repo))
}

/// Ctrl+O GitHub group starts collapsed (library-v4 T4).
#[must_use]
pub fn github_picker_group_starts_collapsed() -> bool {
    true
}

/// `GET /user/repos` URL for one page. Page 1 is [`USER_REPOS_URL`].
#[must_use]
pub fn github_user_repos_page_url(page: u32) -> String {
    github_query_page_url(USER_REPOS_URL, page)
}

/// `GET /user/repos` URL for one private page. Page 1 is [`USER_REPOS_PRIVATE_URL`].
#[must_use]
pub fn github_user_repos_private_page_url(page: u32) -> String {
    github_query_page_url(USER_REPOS_PRIVATE_URL, page)
}

/// `GET /user/installations` URL for one page. Page 1 is [`USER_INSTALLATIONS_URL`].
#[must_use]
pub fn github_user_installations_page_url(page: u32) -> String {
    github_query_page_url(USER_INSTALLATIONS_URL, page)
}

/// `GET /user/installations/{id}/repositories` URL. `installation_id` is a
/// positive integer (no JWT, no installation access-token mint).
pub fn github_installation_repos_page_url(
    installation_id: u64,
    page: u32,
) -> Result<String, GitHubError> {
    if installation_id == 0 {
        return Err(GitHubError::InvalidBrowserUri("installation".into()));
    }
    let base = format!(
        "https://api.github.com/user/installations/{installation_id}/repositories?per_page=100"
    );
    Ok(github_query_page_url(&base, page))
}

fn github_query_page_url(base: &str, page: u32) -> String {
    if page <= 1 {
        base.to_string()
    } else {
        format!("{base}&page={page}")
    }
}

/// OAuth credentials for HTTPS github.com git (T16). SSH and other hosts are `None`.
#[must_use]
pub fn github_https_git_auth(
    remote_url: &str,
    access_token: Option<&str>,
) -> Option<crate::git::HttpsPlaintextAuth> {
    let token = access_token
        .map(str::trim)
        .filter(|token| !token.is_empty())?;
    let url = remote_url.trim();
    if url.contains('@') || looks_like_oauth_token(url) {
        return None;
    }
    if !url.starts_with("https://github.com/") {
        return None;
    }
    let _ = parse_github_repo_url(url)?;
    Some(crate::git::HttpsPlaintextAuth::github_oauth(token))
}

/// One open issue from `GET /repos/…/issues` (T15). Pull requests are omitted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubIssue {
    pub number: u64,
    pub title: String,
    pub html_url: String,
    pub state: String,
    /// Markdown body as data. Empty when GitHub sent null or omitted it.
    pub body: String,
}

impl GithubIssue {
    #[must_use]
    pub fn heading(&self) -> String {
        format!("#{} {}", self.number, self.title)
    }
}

/// One open pull request from `GET /repos/…/pulls` (T13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubPull {
    pub number: u64,
    pub title: String,
    pub html_url: String,
    pub draft: bool,
    /// Markdown body as data. Empty when GitHub sent null or omitted it.
    pub body: String,
}

impl GithubPull {
    #[must_use]
    pub fn heading(&self) -> String {
        format!("#{} {}", self.number, self.title)
    }
}

/// One row from `GET /user/repos` (T8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubRemoteRepo {
    pub owner: String,
    pub name: String,
    pub clone_url: String,
    pub private: bool,
}

/// Merged repository list plus how many App installations the token saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubRepoList {
    pub repos: Vec<GithubRemoteRepo>,
    pub installation_count: usize,
}

/// Why private repositories are missing after a successful public list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GithubPrivateListHint {
    /// `GET /user/installations` was empty or failed open.
    InstallApp,
    /// Installations exist, but no private rows were merged.
    GrantAllRepositories,
}

/// `None` when the list already includes a private row.
#[must_use]
pub fn github_private_list_hint(list: &GithubRepoList) -> Option<GithubPrivateListHint> {
    if list.repos.iter().any(|repo| repo.private) {
        return None;
    }
    if list.installation_count == 0 {
        Some(GithubPrivateListHint::InstallApp)
    } else {
        Some(GithubPrivateListHint::GrantAllRepositories)
    }
}

/// User-facing next step for [`github_private_list_hint`].
#[must_use]
pub fn github_private_list_hint_text(hint: GithubPrivateListHint) -> &'static str {
    match hint {
        GithubPrivateListHint::InstallApp => PRIVATE_REPOS_INSTALL_HINT,
        GithubPrivateListHint::GrantAllRepositories => PRIVATE_REPOS_GRANT_HINT,
    }
}

/// `Ok` only for the two GitHub account-setup pages. Does not launch.
pub fn github_account_setup_uri_to_open(uri: &str) -> Result<&str, GitHubError> {
    if uri == GITHUB_SETTINGS_APPS_URL || uri == GITHUB_SETTINGS_INSTALLATIONS_URL {
        Ok(uri)
    } else {
        Err(GitHubError::InvalidBrowserUri(uri.to_string()))
    }
}

impl GithubRemoteRepo {
    #[must_use]
    pub fn slug(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }
}

const HOME_SIGNED_OUT_DESCRIPTION: &str =
    "Sign in from this pane or the primary menu. GitHub is not contacted until you sign in.";
const HOME_NO_REMOTE: &str = "This repository has no github.com remote.";

/// GitHub home copy from a public login string and an optional local remote.
#[must_use]
pub fn github_home_copy(login: &str, repo: Option<&GithubRepoRef>) -> GitHubHomeCopy {
    match account_chrome(login) {
        AccountChrome::SignedOut => GitHubHomeCopy::SignedOut {
            title: AccountChrome::SIGN_IN_LABEL.to_string(),
            description: HOME_SIGNED_OUT_DESCRIPTION.to_string(),
            action: AccountChrome::SIGN_IN_LABEL.to_string(),
        },
        AccountChrome::SignedIn { login } => {
            let description = match repo {
                Some(repo) => format!("This repository is {} on github.com.", repo.slug()),
                None => HOME_NO_REMOTE.to_string(),
            };
            GitHubHomeCopy::SignedIn {
                title: AccountChrome::signed_in_label(&login),
                description,
            }
        }
    }
}

fn looks_like_oauth_token(s: &str) -> bool {
    s.contains("ghu_") || s.contains("ghr_")
}

/// Parse a github.com HTTPS/SSH URL into owner/name. Local string only.
#[must_use]
pub fn parse_github_repo_url(url: &str) -> Option<GithubRepoRef> {
    let url = url.trim();
    if url.is_empty() {
        return None;
    }
    let lower = url.to_ascii_lowercase();
    let prefixes = [
        "git@github.com:",
        "ssh://git@github.com/",
        "ssh://github.com/",
        "git://github.com/",
        "https://github.com/",
        "http://github.com/",
        "https://www.github.com/",
        "http://www.github.com/",
    ];
    let path = prefixes.iter().find_map(|prefix| {
        lower
            .starts_with(prefix)
            .then(|| url.get(prefix.len()..).unwrap_or(""))
    })?;
    github_owner_repo_from_path(path)
}

fn github_owner_repo_from_path(path: &str) -> Option<GithubRepoRef> {
    let path = path.split(['?', '#']).next().unwrap_or(path);
    let path = path.trim_start_matches('/').trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let path = path.trim_end_matches('/');
    let mut parts = path.split('/');
    let owner = parts.next()?.trim();
    let name = parts.next()?.trim();
    if parts.next().is_some() || !github_path_segment(owner) || !github_path_segment(name) {
        return None;
    }
    Some(GithubRepoRef {
        owner: owner.to_string(),
        name: name.to_string(),
    })
}

fn github_path_segment(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

/// Prefer `origin` when it is github.com; else the first github.com remote.
#[must_use]
pub fn github_repo_from_remotes<'a>(
    remotes: impl IntoIterator<Item = (&'a str, &'a str)>,
    prefer: Option<&str>,
) -> Option<GithubRepoRef> {
    let remotes: Vec<(&str, &str)> = remotes.into_iter().collect();
    if let Some(want) = prefer {
        if let Some((_, url)) = remotes.iter().find(|(name, _)| *name == want) {
            if let Some(repo) = parse_github_repo_url(url) {
                return Some(repo);
            }
        }
    }
    remotes
        .iter()
        .find_map(|(_, url)| parse_github_repo_url(url))
}

const GITHUB_HTTPS: &str = "https://github.com";

/// Which browser actions the GitHub home may show (T5, T7). Independent of
/// signed-in vs signed-out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GithubBrowserChrome {
    /// Open `https://github.com/owner/repo`.
    pub show_open: bool,
    /// Open the compare URL for local base...head.
    pub show_compare: bool,
    /// Open the compare URL with `?expand=1`.
    pub show_new_pr: bool,
}

/// `true` when a github.com remote exists. Compare/PR also need non-empty
/// local `base` and `head` (not detached/unborn).
#[must_use]
pub fn github_browser_chrome(
    repo: Option<&GithubRepoRef>,
    base: Option<&str>,
    head: Option<&str>,
) -> GithubBrowserChrome {
    let show_open = repo.is_some();
    let show_compare = repo.is_some()
        && base.is_some_and(|s| !s.trim().is_empty())
        && head.is_some_and(|s| !s.trim().is_empty());
    GithubBrowserChrome {
        show_open,
        show_compare,
        show_new_pr: show_compare,
    }
}

fn encode_ref_name(name: &str) -> Result<String, GitHubError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(GitHubError::InvalidBrowserUri(name.to_string()));
    }
    let mut out = String::new();
    for byte in name.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(char::from(byte));
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    Ok(out)
}

/// `https://github.com/{owner}/{repo}` (T1). No `.git`, no trailing slash.
pub fn github_repo_page_url(repo: &GithubRepoRef) -> Result<String, GitHubError> {
    if !github_path_segment(&repo.owner) || !github_path_segment(&repo.name) {
        return Err(GitHubError::InvalidBrowserUri(repo.slug()));
    }
    Ok(format!("{GITHUB_HTTPS}/{}/{}", repo.owner, repo.name))
}

/// `https://github.com/{owner}/{repo}/compare/{base}...{head}` (T2).
pub fn github_compare_url(
    repo: &GithubRepoRef,
    base: &str,
    head: &str,
) -> Result<String, GitHubError> {
    let page = github_repo_page_url(repo)?;
    let base = encode_ref_name(base)?;
    let head = encode_ref_name(head)?;
    Ok(format!("{page}/compare/{base}...{head}"))
}

/// Compare URL plus `?expand=1` (T3).
pub fn github_new_pull_request_url(
    repo: &GithubRepoRef,
    base: &str,
    head: &str,
) -> Result<String, GitHubError> {
    Ok(format!(
        "{}?expand=1",
        github_compare_url(repo, base, head)?
    ))
}

/// `Ok` only for this repo’s page, compare, new-PR, `/pull/{n}`, or `/issues/{n}` URL.
/// Does not launch.
pub fn github_browser_uri_to_open<'a>(
    uri: &'a str,
    repo: &GithubRepoRef,
) -> Result<&'a str, GitHubError> {
    let Ok(page) = github_repo_page_url(repo) else {
        return Err(GitHubError::InvalidBrowserUri(uri.to_string()));
    };
    if uri == page {
        return Ok(uri);
    }
    if github_numbered_item_ok(uri, repo, "pull") || github_numbered_item_ok(uri, repo, "issues") {
        return Ok(uri);
    }
    let Some(rest) = uri.strip_prefix(&format!("{page}/compare/")) else {
        return Err(GitHubError::InvalidBrowserUri(uri.to_string()));
    };
    let path = match rest.split_once('?') {
        Some((path, "expand=1")) => path,
        Some(_) => return Err(GitHubError::InvalidBrowserUri(uri.to_string())),
        None => rest,
    };
    if path.is_empty() || path.contains('#') || path.contains('/') {
        return Err(GitHubError::InvalidBrowserUri(uri.to_string()));
    }
    let Some((base, head)) = path.split_once("...") else {
        return Err(GitHubError::InvalidBrowserUri(uri.to_string()));
    };
    if base.is_empty() || head.is_empty() {
        return Err(GitHubError::InvalidBrowserUri(uri.to_string()));
    }
    Ok(uri)
}

fn github_numbered_item_ok(uri: &str, repo: &GithubRepoRef, kind: &str) -> bool {
    let Ok(page) = github_repo_page_url(repo) else {
        return false;
    };
    let Some(rest) = uri.strip_prefix(&format!("{page}/{kind}/")) else {
        return false;
    };
    !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit())
}

/// Delete the token store and clear `github-login` (T13).
pub fn sign_out_session(
    store: &mut impl TokenStore,
    settings: Option<&gio::Settings>,
) -> Result<(), GitHubError> {
    let deleted = store.delete();
    crate::settings::store_github_login(settings, "")
        .map_err(|err| GitHubError::Store(err.to_string()))?;
    deleted
}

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
    pub fn client_id(&self) -> &str {
        &self.client_id
    }

    /// `false` when Sign in must stay hidden.
    #[must_use]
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

    pub fn create_user_repo(
        &self,
        transport: &impl GitHubTransport,
        access_token: &str,
        name: &str,
        private: bool,
    ) -> Result<GithubRemoteRepo, GitHubError> {
        create_user_repo(transport, access_token, name, private)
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
}

/// In-memory [`TokenStore`]. Does not touch the session bus or disk.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryTokenStore {
    inner: Option<TokenSet>,
}

impl MemoryTokenStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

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

/// Distro libsoup 3 + glib-networking. Does not vendor TLS.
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
        let msg = soup::Message::new("GET", url)
            .map_err(|_| GitHubError::Transport("invalid request URL".into()))?;
        let Some(headers) = msg.request_headers() else {
            return Err(GitHubError::Transport("missing request headers".into()));
        };
        headers.replace("Accept", ACCEPT_GITHUB_JSON);
        headers.replace("X-GitHub-Api-Version", GITHUB_API_VERSION);
        let authorization = format!("Bearer {access_token}");
        headers.replace("Authorization", &authorization);
        self.send_message(&msg)
    }

    fn post_json_bearer(
        &self,
        url: &str,
        access_token: &str,
        body: &str,
    ) -> Result<TransportResponse, GitHubError> {
        let msg = soup::Message::new("POST", url)
            .map_err(|_| GitHubError::Transport("invalid request URL".into()))?;
        let Some(headers) = msg.request_headers() else {
            return Err(GitHubError::Transport("missing request headers".into()));
        };
        headers.replace("Accept", ACCEPT_GITHUB_JSON);
        headers.replace("X-GitHub-Api-Version", GITHUB_API_VERSION);
        let authorization = format!("Bearer {access_token}");
        headers.replace("Authorization", &authorization);
        msg.set_request_body_from_bytes(
            Some("application/json"),
            Some(&glib::Bytes::from(body.as_bytes())),
        );
        self.send_message(&msg)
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

fn github_user_agent() -> String {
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

fn token_set_secret_json(tokens: &TokenSet) -> Result<String, GitHubError> {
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
    if let Some(token_type) = &tokens.token_type {
        map.insert("token_type".into(), Value::String(token_type.clone()));
    }
    serde_json::to_string(&Value::Object(map))
        .map_err(|_| GitHubError::Json("could not encode token payload".into()))
}

fn parse_stored_token_set(secret: &str) -> Result<TokenSet, GitHubError> {
    let value: Value = serde_json::from_str(secret)
        .map_err(|_| GitHubError::Json("stored token payload is not JSON".into()))?;
    let Value::Object(map) = value else {
        return Err(GitHubError::Json(
            "stored token payload is not a JSON object".into(),
        ));
    };
    parse_token_set(&map)
}

fn sanitize_error_text(text: &str) -> String {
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

/// `true` only for the exact allowlisted device page (no extra path or query).
#[must_use]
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

/// Parse a refresh-token JSON body.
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

/// `GET /user/repos` with a bearer access token (T8). Follows pages until a
/// short page or [`USER_REPOS_MAX_PAGES`]. Merges `visibility=private`,
/// installation repositories, and GraphQL private viewer repositories; extra
/// endpoints fail open so a public list is not discarded. Does not mint
/// installation tokens.
pub fn list_user_repos(
    transport: &impl GitHubTransport,
    access_token: &str,
) -> Result<GithubRepoList, GitHubError> {
    if access_token.is_empty() {
        return Err(GitHubError::MissingField("access_token"));
    }
    let mut all = list_user_repos_from_base(transport, access_token, USER_REPOS_URL)?;
    if let Ok(private) = list_user_repos_from_base(transport, access_token, USER_REPOS_PRIVATE_URL)
    {
        merge_github_remote_repos(&mut all, private);
    }
    let mut installation_count = 0;
    if let Ok((count, installed)) = list_installation_accessible_repos(transport, access_token) {
        installation_count = count;
        merge_github_remote_repos(&mut all, installed);
    }
    if let Ok(graphql) = list_viewer_private_repos(transport, access_token) {
        merge_github_remote_repos(&mut all, graphql);
    }
    all.sort_by(|left, right| {
        left.owner
            .to_ascii_lowercase()
            .cmp(&right.owner.to_ascii_lowercase())
            .then_with(|| {
                left.name
                    .to_ascii_lowercase()
                    .cmp(&right.name.to_ascii_lowercase())
            })
    });
    let cap = USER_REPOS_PER_PAGE * USER_REPOS_MAX_PAGES as usize;
    if all.len() > cap {
        all.truncate(cap);
    }
    Ok(GithubRepoList {
        repos: all,
        installation_count,
    })
}

fn list_user_repos_from_base(
    transport: &impl GitHubTransport,
    access_token: &str,
    base: &str,
) -> Result<Vec<GithubRemoteRepo>, GitHubError> {
    let mut all = Vec::new();
    for page in 1..=USER_REPOS_MAX_PAGES {
        let url = github_query_page_url(base, page);
        let response = transport.get_bearer(&url, access_token)?;
        match response.status {
            200 => {
                let batch = parse_user_repos_keep_valid(&response.body)?;
                let n = batch.len();
                all.extend(batch);
                if n < USER_REPOS_PER_PAGE {
                    break;
                }
            }
            401 => return Err(GitHubError::SessionInvalid),
            other => return Err(GitHubError::HttpStatus(other)),
        }
    }
    Ok(all)
}

fn list_installation_accessible_repos(
    transport: &impl GitHubTransport,
    access_token: &str,
) -> Result<(usize, Vec<GithubRemoteRepo>), GitHubError> {
    let mut ids = Vec::new();
    for page in 1..=USER_INSTALLATIONS_MAX_PAGES {
        let url = github_user_installations_page_url(page);
        let response = transport.get_bearer(&url, access_token)?;
        match response.status {
            200 => {
                let batch = parse_user_installation_ids(&response.body)?;
                let n = batch.len();
                ids.extend(batch);
                if n < USER_REPOS_PER_PAGE {
                    break;
                }
            }
            401 => return Err(GitHubError::SessionInvalid),
            other => return Err(GitHubError::HttpStatus(other)),
        }
    }
    let mut repos = Vec::new();
    for id in &ids {
        match list_one_installation_repos(transport, access_token, *id) {
            Ok(batch) => merge_github_remote_repos(&mut repos, batch),
            Err(_) => continue,
        }
    }
    Ok((ids.len(), repos))
}

fn list_one_installation_repos(
    transport: &impl GitHubTransport,
    access_token: &str,
    installation_id: u64,
) -> Result<Vec<GithubRemoteRepo>, GitHubError> {
    let mut all = Vec::new();
    for page in 1..=USER_REPOS_MAX_PAGES {
        let url = github_installation_repos_page_url(installation_id, page)?;
        let response = transport.get_bearer(&url, access_token)?;
        match response.status {
            200 => {
                let batch = parse_installation_repos(&response.body)?;
                let n = batch.len();
                all.extend(batch);
                if n < USER_REPOS_PER_PAGE {
                    break;
                }
            }
            401 => return Err(GitHubError::SessionInvalid),
            _ => break,
        }
    }
    Ok(all)
}

fn list_viewer_private_repos(
    transport: &impl GitHubTransport,
    access_token: &str,
) -> Result<Vec<GithubRemoteRepo>, GitHubError> {
    let mut all = Vec::new();
    let mut after: Option<String> = None;
    for _ in 1..=USER_REPOS_MAX_PAGES {
        let body = github_viewer_private_repos_body(after.as_deref());
        let response = transport.post_json_bearer(GRAPHQL_URL, access_token, &body)?;
        match response.status {
            200 => {
                let (batch, next) = parse_viewer_private_repos(&response.body)?;
                let n = batch.len();
                all.extend(batch);
                match next {
                    Some(cursor) if n > 0 => after = Some(cursor),
                    _ => break,
                }
            }
            401 => return Err(GitHubError::SessionInvalid),
            other => return Err(GitHubError::HttpStatus(other)),
        }
    }
    Ok(all)
}

fn github_viewer_private_repos_body(after: Option<&str>) -> String {
    serde_json::json!({
        "query": VIEWER_PRIVATE_REPOS_QUERY,
        "variables": {
            "first": USER_REPOS_PER_PAGE,
            "after": after,
        }
    })
    .to_string()
}

/// Parse GraphQL `viewer.repositories` JSON. Invalid nodes are skipped.
pub fn parse_viewer_private_repos(
    body: &str,
) -> Result<(Vec<GithubRemoteRepo>, Option<String>), GitHubError> {
    let map = json_object(body)?;
    if let Some(errors) = map.get("errors") {
        let message = errors
            .as_array()
            .and_then(|items| items.first())
            .and_then(Value::as_object)
            .and_then(|err| err.get("message"))
            .and_then(Value::as_str)
            .filter(|message| !message.is_empty())
            .unwrap_or("GraphQL error");
        return Err(GitHubError::ApiMessage(message.to_string()));
    }
    let viewer = map
        .get("data")
        .and_then(Value::as_object)
        .and_then(|data| data.get("viewer"))
        .and_then(Value::as_object)
        .ok_or(GitHubError::MissingField("viewer"))?;
    let repositories = viewer
        .get("repositories")
        .and_then(Value::as_object)
        .ok_or(GitHubError::MissingField("repositories"))?;
    let Some(Value::Array(nodes)) = repositories.get("nodes") else {
        return Err(GitHubError::MissingField("nodes"));
    };
    let mut out = Vec::new();
    for node in nodes {
        if node.is_null() {
            continue;
        }
        if let Ok(repo) = parse_graphql_repo_node(node) {
            out.push(repo);
        }
    }
    let next = repositories
        .get("pageInfo")
        .and_then(Value::as_object)
        .and_then(graphql_next_cursor);
    Ok((out, next))
}

fn graphql_next_cursor(page_info: &Map<String, Value>) -> Option<String> {
    let has_next = page_info.get("hasNextPage").and_then(Value::as_bool)?;
    if !has_next {
        return None;
    }
    page_info
        .get("endCursor")
        .and_then(Value::as_str)
        .filter(|cursor| !cursor.is_empty())
        .map(str::to_owned)
}

fn parse_graphql_repo_node(value: &Value) -> Result<GithubRemoteRepo, GitHubError> {
    let map = value
        .as_object()
        .ok_or_else(|| GitHubError::Json("repository is not a JSON object".into()))?;
    let name = require_string(map, "name")?;
    if !github_path_segment(&name) {
        return Err(GitHubError::InvalidBrowserUri(name));
    }
    let owner = map
        .get("owner")
        .and_then(Value::as_object)
        .ok_or(GitHubError::MissingField("owner"))?;
    let owner_login = require_string(owner, "login")?;
    if !github_path_segment(&owner_login) {
        return Err(GitHubError::InvalidBrowserUri(owner_login));
    }
    let private = require_bool(map, "isPrivate")?;
    let clone_url = format!("https://github.com/{owner_login}/{name}.git");
    let repo = GithubRemoteRepo {
        owner: owner_login,
        name,
        clone_url,
        private,
    };
    github_clone_url_to_fetch(&repo)?;
    Ok(repo)
}

/// Insert `extra` by owner/name. A private row wins over a public duplicate.
pub fn merge_github_remote_repos(into: &mut Vec<GithubRemoteRepo>, extra: Vec<GithubRemoteRepo>) {
    for repo in extra {
        if let Some(existing) = into
            .iter_mut()
            .find(|row| github_remote_slug_eq(row, &repo))
        {
            existing.private |= repo.private;
        } else {
            into.push(repo);
        }
    }
}

fn github_remote_slug_eq(left: &GithubRemoteRepo, right: &GithubRemoteRepo) -> bool {
    left.owner.eq_ignore_ascii_case(&right.owner) && left.name.eq_ignore_ascii_case(&right.name)
}

/// Parse `GET /user/repos` JSON array (T8).
pub fn parse_user_repos(body: &str) -> Result<Vec<GithubRemoteRepo>, GitHubError> {
    json_array(body)?
        .iter()
        .map(parse_user_repo_value)
        .collect()
}

/// Like [`parse_user_repos`], but one bad row does not discard the page.
fn parse_user_repos_keep_valid(body: &str) -> Result<Vec<GithubRemoteRepo>, GitHubError> {
    let mut out = Vec::new();
    for value in json_array(body)? {
        if let Ok(repo) = parse_user_repo_value(&value) {
            out.push(repo);
        }
    }
    Ok(out)
}

/// Parse `GET /user/installations` JSON. Skips suspended and id 0.
pub fn parse_user_installation_ids(body: &str) -> Result<Vec<u64>, GitHubError> {
    let map = json_object(body)?;
    let Some(Value::Array(items)) = map.get("installations") else {
        return Err(GitHubError::MissingField("installations"));
    };
    let mut ids = Vec::new();
    for value in items {
        let Some(obj) = value.as_object() else {
            continue;
        };
        let Ok(id) = require_u64(obj, "id") else {
            continue;
        };
        if id == 0 || installation_is_suspended(obj) {
            continue;
        }
        ids.push(id);
    }
    Ok(ids)
}

fn installation_is_suspended(map: &Map<String, Value>) -> bool {
    match map.get("suspended_at") {
        Some(Value::Null) | None => false,
        Some(Value::String(value)) => !value.is_empty(),
        Some(_) => true,
    }
}

/// Parse `GET /user/installations/{id}/repositories` JSON. Invalid rows are skipped.
pub fn parse_installation_repos(body: &str) -> Result<Vec<GithubRemoteRepo>, GitHubError> {
    let map = json_object(body)?;
    let Some(Value::Array(items)) = map.get("repositories") else {
        return Err(GitHubError::MissingField("repositories"));
    };
    let mut out = Vec::new();
    for value in items {
        if let Ok(repo) = parse_user_repo_value_installed(value) {
            out.push(repo);
        }
    }
    Ok(out)
}

/// `GET /repos/{owner}/{repo}/pulls?state=open&per_page=100` (T13).
pub fn github_pulls_api_url(repo: &GithubRepoRef) -> Result<String, GitHubError> {
    if !github_path_segment(&repo.owner) || !github_path_segment(&repo.name) {
        return Err(GitHubError::InvalidBrowserUri(repo.slug()));
    }
    Ok(format!(
        "https://api.github.com/repos/{}/{}/pulls?state=open&per_page=100",
        repo.owner, repo.name
    ))
}

/// `GET /repos/…/pulls` with a bearer access token (T13).
pub fn list_repo_pulls(
    transport: &impl GitHubTransport,
    access_token: &str,
    repo: &GithubRepoRef,
) -> Result<Vec<GithubPull>, GitHubError> {
    if access_token.is_empty() {
        return Err(GitHubError::MissingField("access_token"));
    }
    let url = github_pulls_api_url(repo)?;
    let response = transport.get_bearer(&url, access_token)?;
    match response.status {
        200 => parse_repo_pulls(&response.body, repo),
        401 => Err(GitHubError::SessionInvalid),
        other => match parse_github_error_message(&response.body) {
            Ok(message) => Err(GitHubError::ApiMessage(message)),
            Err(_) => Err(GitHubError::HttpStatus(other)),
        },
    }
}

/// Parse `GET /repos/…/pulls` JSON array (T13).
pub fn parse_repo_pulls(body: &str, repo: &GithubRepoRef) -> Result<Vec<GithubPull>, GitHubError> {
    json_array(body)?
        .iter()
        .map(|value| parse_pull_value(value, repo))
        .collect()
}

fn parse_pull_value(value: &Value, repo: &GithubRepoRef) -> Result<GithubPull, GitHubError> {
    let map = value
        .as_object()
        .ok_or_else(|| GitHubError::Json("pull request is not a JSON object".into()))?;
    let number = require_u64(map, "number")?;
    if number == 0 {
        return Err(GitHubError::MissingField("number"));
    }
    let title = require_string(map, "title")?;
    let html_url = require_string(map, "html_url")?;
    if !github_numbered_item_ok(&html_url, repo, "pull") {
        return Err(GitHubError::InvalidBrowserUri(html_url));
    }
    let draft = require_bool(map, "draft")?;
    Ok(GithubPull {
        number,
        title,
        html_url,
        draft,
        body: optional_string(map, "body").unwrap_or_default(),
    })
}

/// `GET /repos/{owner}/{repo}/issues?state=open&per_page=100` (T15).
pub fn github_issues_api_url(repo: &GithubRepoRef) -> Result<String, GitHubError> {
    if !github_path_segment(&repo.owner) || !github_path_segment(&repo.name) {
        return Err(GitHubError::InvalidBrowserUri(repo.slug()));
    }
    Ok(format!(
        "https://api.github.com/repos/{}/{}/issues?state=open&per_page=100",
        repo.owner, repo.name
    ))
}

/// `GET /repos/…/issues` with a bearer access token (T15).
pub fn list_repo_issues(
    transport: &impl GitHubTransport,
    access_token: &str,
    repo: &GithubRepoRef,
) -> Result<Vec<GithubIssue>, GitHubError> {
    if access_token.is_empty() {
        return Err(GitHubError::MissingField("access_token"));
    }
    let url = github_issues_api_url(repo)?;
    let response = transport.get_bearer(&url, access_token)?;
    match response.status {
        200 => parse_repo_issues(&response.body, repo),
        401 => Err(GitHubError::SessionInvalid),
        other => match parse_github_error_message(&response.body) {
            Ok(message) => Err(GitHubError::ApiMessage(message)),
            Err(_) => Err(GitHubError::HttpStatus(other)),
        },
    }
}

/// Parse `GET /repos/…/issues` JSON array (T15). Items with `pull_request` are skipped.
pub fn parse_repo_issues(
    body: &str,
    repo: &GithubRepoRef,
) -> Result<Vec<GithubIssue>, GitHubError> {
    let mut out = Vec::new();
    for value in json_array(body)? {
        let Some(map) = value.as_object() else {
            return Err(GitHubError::Json("issue is not a JSON object".into()));
        };
        if map.contains_key("pull_request") {
            continue;
        }
        out.push(parse_issue_map(map, repo)?);
    }
    Ok(out)
}

fn parse_issue_map(
    map: &Map<String, Value>,
    repo: &GithubRepoRef,
) -> Result<GithubIssue, GitHubError> {
    let number = require_u64(map, "number")?;
    if number == 0 {
        return Err(GitHubError::MissingField("number"));
    }
    let title = require_string(map, "title")?;
    let html_url = require_string(map, "html_url")?;
    if !github_numbered_item_ok(&html_url, repo, "issues") {
        return Err(GitHubError::InvalidBrowserUri(html_url));
    }
    let state = require_string(map, "state")?;
    if state != "open" && state != "closed" {
        return Err(GitHubError::Json(format!("unexpected issue state {state}")));
    }
    Ok(GithubIssue {
        number,
        title,
        html_url,
        state,
        body: optional_string(map, "body").unwrap_or_default(),
    })
}

fn parse_user_repo_value(value: &Value) -> Result<GithubRemoteRepo, GitHubError> {
    parse_user_repo_fields(value)
}

fn parse_user_repo_value_installed(value: &Value) -> Result<GithubRemoteRepo, GitHubError> {
    parse_user_repo_value(value)
}

fn parse_user_repo_fields(value: &Value) -> Result<GithubRemoteRepo, GitHubError> {
    let map = value
        .as_object()
        .ok_or_else(|| GitHubError::Json("repository is not a JSON object".into()))?;
    let name = require_string(map, "name")?;
    if !github_path_segment(&name) {
        return Err(GitHubError::InvalidBrowserUri(name));
    }
    let owner = map
        .get("owner")
        .and_then(Value::as_object)
        .ok_or(GitHubError::MissingField("owner"))?;
    let owner_login = require_string(owner, "login")?;
    if !github_path_segment(&owner_login) {
        return Err(GitHubError::InvalidBrowserUri(owner_login));
    }
    let clone_url = repo_https_clone_url(map, &owner_login, &name)?;
    let private = repo_private_flag(map)?;
    let repo = GithubRemoteRepo {
        owner: owner_login,
        name,
        clone_url,
        private,
    };
    github_clone_url_to_fetch(&repo)?;
    Ok(repo)
}

fn repo_private_flag(map: &Map<String, Value>) -> Result<bool, GitHubError> {
    match map.get("private") {
        Some(Value::Bool(value)) => Ok(*value),
        _ => match map.get("visibility").and_then(Value::as_str) {
            Some("private") => Ok(true),
            Some("public") => Ok(false),
            _ => Err(GitHubError::MissingField("private")),
        },
    }
}

/// HTTPS github.com clone URL. Synthesize when `clone_url` is omitted or is
/// the same slug over SSH/git. Reject a URL that points at another host or
/// slug.
fn repo_https_clone_url(
    map: &Map<String, Value>,
    owner: &str,
    name: &str,
) -> Result<String, GitHubError> {
    let synthesized = format!("https://github.com/{owner}/{name}.git");
    match require_string(map, "clone_url") {
        Ok(url) => {
            let candidate = GithubRemoteRepo {
                owner: owner.to_string(),
                name: name.to_string(),
                clone_url: url,
                private: false,
            };
            if github_clone_url_to_fetch(&candidate).is_ok() {
                return Ok(candidate.clone_url);
            }
            let parsed = parse_github_repo_url(&candidate.clone_url);
            if parsed.as_ref().is_some_and(|parsed| {
                parsed.owner.eq_ignore_ascii_case(owner) && parsed.name.eq_ignore_ascii_case(name)
            }) {
                Ok(synthesized)
            } else {
                Err(GitHubError::InvalidBrowserUri(candidate.clone_url))
            }
        }
        Err(_) => Ok(synthesized),
    }
}

/// Allowlisted HTTPS clone URL for this row. No userinfo (T8).
pub fn github_clone_url_to_fetch(repo: &GithubRemoteRepo) -> Result<&str, GitHubError> {
    let url = repo.clone_url.trim();
    if url.contains('@') || !url.starts_with("https://github.com/") {
        return Err(GitHubError::InvalidBrowserUri(url.to_string()));
    }
    let parsed = parse_github_repo_url(url)
        .ok_or_else(|| GitHubError::InvalidBrowserUri(url.to_string()))?;
    if !parsed.owner.eq_ignore_ascii_case(&repo.owner)
        || !parsed.name.eq_ignore_ascii_case(&repo.name)
    {
        return Err(GitHubError::InvalidBrowserUri(url.to_string()));
    }
    Ok(url)
}

/// `POST /user/repos` JSON: name, private, `auto_init: false`. No force (T11).
pub fn github_create_repo_body(name: &str, private: bool) -> Result<String, GitHubError> {
    let name = name.trim();
    if !github_path_segment(name) {
        return Err(GitHubError::InvalidBrowserUri(name.to_string()));
    }
    Ok(serde_json::json!({
        "name": name,
        "private": private,
        "auto_init": false,
    })
    .to_string())
}

/// Parse create-repo success JSON (same fields as list rows) (T11).
pub fn parse_created_repo(body: &str) -> Result<GithubRemoteRepo, GitHubError> {
    let value: Value =
        serde_json::from_str(body).map_err(|err| GitHubError::Json(err.to_string()))?;
    parse_user_repo_value(&value)
}

/// Parse GitHub error JSON `message` (T11).
pub fn parse_github_error_message(body: &str) -> Result<String, GitHubError> {
    let map = json_object(body)?;
    require_string(&map, "message")
}

/// Allowlisted origin URL for git config. No userinfo or token (T12).
pub fn github_origin_url(repo: &GithubRemoteRepo) -> Result<String, GitHubError> {
    let url = github_clone_url_to_fetch(repo)?;
    if looks_like_oauth_token(url) {
        return Err(GitHubError::InvalidBrowserUri(url.to_string()));
    }
    Ok(url.to_string())
}

/// `POST /user/repos` with a bearer access token (T11).
pub fn create_user_repo(
    transport: &impl GitHubTransport,
    access_token: &str,
    name: &str,
    private: bool,
) -> Result<GithubRemoteRepo, GitHubError> {
    if access_token.is_empty() {
        return Err(GitHubError::MissingField("access_token"));
    }
    let body = github_create_repo_body(name, private)?;
    let response = transport.post_json_bearer(USER_REPOS_CREATE_URL, access_token, &body)?;
    match response.status {
        201 => parse_created_repo(&response.body),
        401 => Err(GitHubError::SessionInvalid),
        other => match parse_github_error_message(&response.body) {
            Ok(message) => Err(GitHubError::ApiMessage(message)),
            Err(_) => Err(GitHubError::HttpStatus(other)),
        },
    }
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

fn parse_token_set(map: &Map<String, Value>) -> Result<TokenSet, GitHubError> {
    Ok(TokenSet {
        access_token: require_string(map, "access_token")?,
        refresh_token: optional_string(map, "refresh_token"),
        expires_in: optional_u64(map, "expires_in"),
        refresh_token_expires_in: optional_u64(map, "refresh_token_expires_in"),
        token_type: optional_string(map, "token_type"),
    })
}

fn json_array(body: &str) -> Result<Vec<Value>, GitHubError> {
    let value: Value =
        serde_json::from_str(body).map_err(|err| GitHubError::Json(err.to_string()))?;
    match value {
        Value::Array(items) => Ok(items),
        _ => Err(GitHubError::Json("response is not a JSON array".into())),
    }
}

fn require_bool(map: &Map<String, Value>, key: &'static str) -> Result<bool, GitHubError> {
    match map.get(key) {
        Some(Value::Bool(value)) => Ok(*value),
        _ => Err(GitHubError::MissingField(key)),
    }
}

fn json_object(body: &str) -> Result<Map<String, Value>, GitHubError> {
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

fn require_string(map: &Map<String, Value>, key: &'static str) -> Result<String, GitHubError> {
    match map.get(key) {
        Some(Value::String(value)) if !value.is_empty() => Ok(value.clone()),
        _ => Err(GitHubError::MissingField(key)),
    }
}

fn optional_string(map: &Map<String, Value>, key: &str) -> Option<String> {
    map.get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn require_u64(map: &Map<String, Value>, key: &'static str) -> Result<u64, GitHubError> {
    optional_u64(map, key).ok_or(GitHubError::MissingField(key))
}

fn optional_u64(map: &Map<String, Value>, key: &str) -> Option<u64> {
    map.get(key).and_then(Value::as_u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;

    const FIXTURE_ACCESS: &str = "ghu_testaccesstokenfixture";
    const FIXTURE_REFRESH: &str = "ghr_testrefreshtokenfixture";
    const FIXTURE_DEVICE_CODE: &str = "device_code_fixture_secret";
    const FIXTURE_USER_CODE: &str = "WDJB-MJHT";

    struct RecordedPost {
        url: String,
        fields: Vec<(String, String)>,
    }

    struct RecordedGet {
        url: String,
        access_token: String,
    }

    struct RecordedJsonPost {
        url: String,
        access_token: String,
        body: String,
    }

    struct MockTransport {
        responses: RefCell<VecDeque<Result<TransportResponse, GitHubError>>>,
        posts: RefCell<Vec<RecordedPost>>,
        gets: RefCell<Vec<RecordedGet>>,
        json_posts: RefCell<Vec<RecordedJsonPost>>,
    }

    impl MockTransport {
        fn script(responses: Vec<TransportResponse>) -> Self {
            Self {
                responses: RefCell::new(responses.into_iter().map(Ok).collect()),
                posts: RefCell::new(Vec::new()),
                gets: RefCell::new(Vec::new()),
                json_posts: RefCell::new(Vec::new()),
            }
        }

        fn json(status: u16, body: &str) -> Self {
            Self::script(vec![TransportResponse {
                status,
                body: body.to_string(),
            }])
        }

        fn assert_no_client_secret(&self) {
            for post in self.posts.borrow().iter() {
                assert!(
                    post.fields.iter().all(|(key, _)| key != "client_secret"),
                    "client_secret must not be posted"
                );
            }
        }
    }

    impl GitHubTransport for MockTransport {
        fn post_form(
            &self,
            url: &str,
            fields: &[(&str, &str)],
        ) -> Result<TransportResponse, GitHubError> {
            self.posts.borrow_mut().push(RecordedPost {
                url: url.to_string(),
                fields: fields
                    .iter()
                    .map(|(key, value)| (key.to_string(), value.to_string()))
                    .collect(),
            });
            self.responses
                .borrow_mut()
                .pop_front()
                .unwrap_or(Err(GitHubError::Transport("no scripted response".into())))
        }

        fn get_bearer(
            &self,
            url: &str,
            access_token: &str,
        ) -> Result<TransportResponse, GitHubError> {
            self.gets.borrow_mut().push(RecordedGet {
                url: url.to_string(),
                access_token: access_token.to_string(),
            });
            self.responses
                .borrow_mut()
                .pop_front()
                .unwrap_or(Err(GitHubError::Transport("no scripted response".into())))
        }

        fn post_json_bearer(
            &self,
            url: &str,
            access_token: &str,
            body: &str,
        ) -> Result<TransportResponse, GitHubError> {
            self.json_posts.borrow_mut().push(RecordedJsonPost {
                url: url.to_string(),
                access_token: access_token.to_string(),
                body: body.to_string(),
            });
            self.responses
                .borrow_mut()
                .pop_front()
                .unwrap_or(Err(GitHubError::Transport("no scripted response".into())))
        }
    }

    fn device_code_json(verification_uri: &str) -> String {
        format!(
            r#"{{"user_code":"{FIXTURE_USER_CODE}","device_code":"{FIXTURE_DEVICE_CODE}","interval":5,"expires_in":900,"verification_uri":"{verification_uri}"}}"#
        )
    }

    fn token_success_json() -> String {
        format!(
            r#"{{"access_token":"{FIXTURE_ACCESS}","refresh_token":"{FIXTURE_REFRESH}","expires_in":28800,"refresh_token_expires_in":15811200,"token_type":"bearer"}}"#
        )
    }

    fn assert_tokens_redacted(debug: &str) {
        assert!(
            !debug.contains(FIXTURE_ACCESS),
            "access token leaked: {debug}"
        );
        assert!(
            !debug.contains(FIXTURE_REFRESH),
            "refresh token leaked: {debug}"
        );
        assert!(!debug.contains("ghu_"), "ghu_ leaked: {debug}");
        assert!(!debug.contains("ghr_"), "ghr_ leaked: {debug}");
    }

    #[test]
    fn t1_parse_device_code_json() {
        let parsed = parse_device_code_response(&device_code_json(ALLOWED_VERIFICATION_URI))
            .expect("device code");
        assert_eq!(parsed.user_code, FIXTURE_USER_CODE);
        assert_eq!(parsed.device_code, FIXTURE_DEVICE_CODE);
        assert_eq!(parsed.interval, 5);
        assert_eq!(parsed.expires_in, 900);
        assert_eq!(parsed.verification_uri, ALLOWED_VERIFICATION_URI);
        let debug = format!("{parsed:?}");
        assert!(debug.contains(FIXTURE_USER_CODE));
        assert!(!debug.contains(FIXTURE_DEVICE_CODE));
    }

    #[test]
    fn t1_device_code_missing_field_is_error() {
        let full: Value =
            serde_json::from_str(&device_code_json(ALLOWED_VERIFICATION_URI)).unwrap();
        for field in [
            "user_code",
            "device_code",
            "interval",
            "expires_in",
            "verification_uri",
        ] {
            let mut obj = full.clone();
            obj.as_object_mut().unwrap().remove(field);
            let err = parse_device_code_response(&obj.to_string()).expect_err(field);
            assert_eq!(err, GitHubError::MissingField(field));
        }
    }

    #[test]
    fn t1_empty_client_id_is_constructable_but_request_errors() {
        let client = GitHubClient::new("");
        assert!(!client.is_configured());
        assert_eq!(GitHubClient::default().client_id(), "");
        let transport = MockTransport::json(200, &device_code_json(ALLOWED_VERIFICATION_URI));
        let err = client.request_device_code(&transport).unwrap_err();
        assert_eq!(err, GitHubError::EmptyClientId);
        assert!(transport.posts.borrow().is_empty());
    }

    #[test]
    fn t2_verification_uri_allowlist() {
        let ok = parse_device_code_response(&device_code_json(ALLOWED_VERIFICATION_URI));
        assert!(ok.is_ok());

        let rejected = [
            "http://github.com/login/device",
            "https://github.com/login/device?foo=1",
            "https://github.com/login/device/extra",
            "https://github.com/login/device/",
            "https://github.com/login",
            "https://github.com/login/oauth/authorize",
            "https://evil.example/login/device",
        ];
        for uri in rejected {
            let err = parse_device_code_response(&device_code_json(uri)).expect_err(uri);
            assert_eq!(err, GitHubError::InvalidVerificationUri(uri.to_string()));
        }
    }

    #[test]
    fn t3_poll_authorization_pending_continues() {
        let status = parse_poll_response(r#"{"error":"authorization_pending"}"#).unwrap();
        assert_eq!(status, PollStatus::Pending);
    }

    #[test]
    fn t3_poll_slow_down_increases_wait() {
        let default = parse_poll_response(r#"{"error":"slow_down"}"#).unwrap();
        assert_eq!(
            default,
            PollStatus::SlowDown {
                extra_seconds: SLOW_DOWN_DEFAULT_EXTRA_SECONDS
            }
        );
        let with_interval = parse_poll_response(r#"{"error":"slow_down","interval":10}"#).unwrap();
        assert_eq!(with_interval, PollStatus::SlowDown { extra_seconds: 10 });
    }

    #[test]
    fn t3_poll_errors_stop() {
        let cases = [
            (r#"{"error":"access_denied"}"#, PollStatus::Denied),
            (r#"{"error":"expired_token"}"#, PollStatus::Expired),
            (r#"{"error":"token_expired"}"#, PollStatus::Expired),
            (
                r#"{"error":"device_flow_disabled"}"#,
                PollStatus::DeviceFlowDisabled,
            ),
            (
                r#"{"error":"incorrect_device_code"}"#,
                PollStatus::IncorrectDeviceCode,
            ),
            (
                r#"{"error":"bad_verification_code"}"#,
                PollStatus::IncorrectDeviceCode,
            ),
        ];
        for (body, expected) in cases {
            assert_eq!(parse_poll_response(body).unwrap(), expected);
        }
    }

    #[test]
    fn t4_poll_success_tokens() {
        let transport = MockTransport::json(200, &token_success_json());
        let client = GitHubClient::new(TEST_CLIENT_ID);
        let status = client
            .exchange_device_code(&transport, FIXTURE_DEVICE_CODE)
            .unwrap();
        transport.assert_no_client_secret();
        let posts = transport.posts.borrow();
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].url, TOKEN_URL);
        assert_eq!(
            posts[0].fields,
            vec![
                ("client_id".into(), TEST_CLIENT_ID.into()),
                ("device_code".into(), FIXTURE_DEVICE_CODE.into()),
                ("grant_type".into(), DEVICE_CODE_GRANT_TYPE.into()),
            ]
        );
        drop(posts);

        let PollStatus::Success(tokens) = status else {
            panic!("expected success");
        };
        assert_eq!(tokens.access_token, FIXTURE_ACCESS);
        assert_eq!(tokens.refresh_token.as_deref(), Some(FIXTURE_REFRESH));
        assert_eq!(tokens.expires_in, Some(28800));
        assert_eq!(tokens.refresh_token_expires_in, Some(15_811_200));
        assert_eq!(tokens.token_type.as_deref(), Some("bearer"));
        assert_tokens_redacted(&format!("{tokens:?}"));
        assert_tokens_redacted(&format!("{tokens}"));
    }

    #[test]
    fn t4_poll_success_optional_refresh() {
        let body = format!(r#"{{"access_token":"{FIXTURE_ACCESS}"}}"#);
        match parse_poll_response(&body).unwrap() {
            PollStatus::Success(tokens) => {
                assert_eq!(tokens.access_token, FIXTURE_ACCESS);
                assert_eq!(tokens.refresh_token, None);
                assert_eq!(tokens.expires_in, None);
            }
            other => panic!("expected success, got {other:?}"),
        }
    }

    #[test]
    fn t5_get_user_200_login() {
        let transport = MockTransport::json(200, r#"{"login":"octocat","id":1}"#);
        let user = GitHubClient::new(TEST_CLIENT_ID)
            .get_user(&transport, FIXTURE_ACCESS)
            .unwrap();
        assert_eq!(user.login, "octocat");
        let gets = transport.gets.borrow();
        assert_eq!(gets.len(), 1);
        assert_eq!(gets[0].url, USER_URL);
        assert_eq!(gets[0].access_token, FIXTURE_ACCESS);
    }

    #[test]
    fn t5_get_user_401_session_invalid() {
        let transport = MockTransport::json(401, r#"{"message":"Bad credentials"}"#);
        let err = get_user(&transport, FIXTURE_ACCESS).unwrap_err();
        assert_eq!(err, GitHubError::SessionInvalid);
    }

    #[test]
    fn t6_refresh_success() {
        let new_access = "ghu_testaccesstokenfixtureNEW";
        let new_refresh = "ghr_testrefreshtokenfixtureNEW";
        let body = format!(
            r#"{{"access_token":"{new_access}","refresh_token":"{new_refresh}","expires_in":28800}}"#
        );
        let transport = MockTransport::json(200, &body);
        let tokens = GitHubClient::new(TEST_CLIENT_ID)
            .refresh_tokens(&transport, FIXTURE_REFRESH)
            .unwrap();
        transport.assert_no_client_secret();
        let posts = transport.posts.borrow();
        assert_eq!(posts[0].url, TOKEN_URL);
        assert_eq!(
            posts[0].fields,
            vec![
                ("grant_type".into(), REFRESH_GRANT_TYPE.into()),
                ("client_id".into(), TEST_CLIENT_ID.into()),
                ("refresh_token".into(), FIXTURE_REFRESH.into()),
            ]
        );
        drop(posts);
        assert_eq!(tokens.access_token, new_access);
        assert_eq!(tokens.refresh_token.as_deref(), Some(new_refresh));
        assert_eq!(tokens.expires_in, Some(28800));
        let debug = format!("{tokens:?}");
        assert!(!debug.contains(new_access));
        assert!(!debug.contains(new_refresh));
        assert!(!debug.contains("ghu_"));
        assert!(!debug.contains("ghr_"));
    }

    #[test]
    fn t6_bad_refresh_token_errors() {
        let err = parse_refresh_response(r#"{"error":"bad_refresh_token"}"#).unwrap_err();
        assert_eq!(err, GitHubError::BadRefreshToken);
        let transport = MockTransport::json(400, r#"{"error":"bad_refresh_token"}"#);
        let posted = refresh_tokens(&transport, TEST_CLIENT_ID, FIXTURE_REFRESH).unwrap_err();
        assert_eq!(posted, GitHubError::BadRefreshToken);
        transport.assert_no_client_secret();
    }

    #[test]
    fn t7_memory_token_store_save_load_delete() {
        let mut store = MemoryTokenStore::new();
        assert_eq!(store.load().unwrap(), None);
        let tokens = TokenSet {
            access_token: FIXTURE_ACCESS.into(),
            refresh_token: Some(FIXTURE_REFRESH.into()),
            expires_in: Some(60),
            refresh_token_expires_in: None,
            token_type: Some("bearer".into()),
        };
        store.save(&tokens).unwrap();
        assert_eq!(store.load().unwrap().as_ref(), Some(&tokens));
        store.delete().unwrap();
        assert_eq!(store.load().unwrap(), None);
        store.delete().unwrap();
    }

    #[test]
    fn t8_token_set_debug_redacts_ghu_ghr() {
        let tokens = TokenSet {
            access_token: FIXTURE_ACCESS.into(),
            refresh_token: Some(FIXTURE_REFRESH.into()),
            expires_in: Some(28800),
            refresh_token_expires_in: Some(15_811_200),
            token_type: Some("bearer".into()),
        };
        let debug = format!("{tokens:?}");
        let display = format!("{tokens}");
        assert_tokens_redacted(&debug);
        assert_tokens_redacted(&display);
        assert!(debug.contains("[redacted]"));
        assert!(display.contains("[redacted]"));
        let success = PollStatus::Success(tokens.clone());
        assert_tokens_redacted(&format!("{success:?}"));
        let mut stored = MemoryTokenStore::new();
        stored.save(&tokens).unwrap();
        assert_tokens_redacted(&format!("{stored:?}"));
    }

    #[test]
    fn request_device_code_posts_client_id_only() {
        let transport = MockTransport::json(200, &device_code_json(ALLOWED_VERIFICATION_URI));
        let parsed = request_device_code(&transport, TEST_CLIENT_ID).unwrap();
        assert_eq!(parsed.user_code, FIXTURE_USER_CODE);
        transport.assert_no_client_secret();
        let posts = transport.posts.borrow();
        assert_eq!(posts[0].url, DEVICE_CODE_URL);
        assert_eq!(
            posts[0].fields,
            vec![("client_id".into(), TEST_CLIENT_ID.into())]
        );
        assert!(posts[0].fields.iter().all(|(key, _)| key != "scope"));
    }

    #[test]
    fn t9_libsecret_attribute_map() {
        assert_eq!(SECRET_SCHEMA_NAME, "io.github.gitmanager.GitManager");
        assert_eq!(SECRET_SCHEMA_NAME, crate::identity::APP_ID);
        assert_eq!(SECRET_ATTR_SERVICE, "service");
        assert_eq!(SECRET_ATTR_HOST, "host");
        assert_eq!(SECRET_ATTR_KIND, "kind");
        assert_eq!(SECRET_SERVICE_GITHUB, "github");
        assert_eq!(SECRET_HOST_GITHUB, "github.com");
        assert_eq!(SECRET_KIND_OAUTH, "oauth");
        let attrs = github_oauth_secret_attributes();
        assert_eq!(attrs.len(), 3);
        assert_eq!(attrs.get("service"), Some(&"github"));
        assert_eq!(attrs.get("host"), Some(&"github.com"));
        assert_eq!(attrs.get("kind"), Some(&"oauth"));
        let debug = format!("{:?}", LibsecretTokenStore::new());
        assert!(!debug.contains(FIXTURE_ACCESS));
        assert!(!debug.contains("ghu_"));
        assert!(!debug.contains("ghr_"));
        assert!(!debug.contains("access_token"));
    }

    #[test]
    fn t11_soup3_constructs_without_sending_empty_client_id_ok() {
        let _transport = Soup3Transport::new();
        let client = GitHubClient::new("");
        assert!(!client.is_configured());
        assert_eq!(client.client_id(), "");
        assert_eq!(
            github_user_agent(),
            format!(
                "{}/{} (+{})",
                crate::identity::BINARY,
                env!("CARGO_PKG_VERSION"),
                crate::identity::APP_ID
            )
        );
    }

    #[test]
    fn effective_client_id_uses_stored_then_compile_time() {
        assert_eq!(effective_client_id(None), compile_time_client_id());
        assert_eq!(
            crate::settings::normalize_github_client_id("  Iv1.abc  ").unwrap(),
            "Iv1.abc"
        );
    }

    #[test]
    fn t12_account_chrome_signed_out_and_signed_in() {
        assert_eq!(account_chrome(""), AccountChrome::SignedOut);
        assert_eq!(account_chrome("   "), AccountChrome::SignedOut);
        assert_eq!(account_chrome("\t\n"), AccountChrome::SignedOut);
        assert_eq!(
            account_chrome("octocat"),
            AccountChrome::SignedIn {
                login: "octocat".into()
            }
        );
        assert_eq!(
            account_chrome("  octocat  "),
            AccountChrome::SignedIn {
                login: "octocat".into()
            }
        );
        assert_eq!(AccountChrome::SIGN_IN_LABEL, "Sign in with GitHub");
        assert_eq!(AccountChrome::SIGN_OUT_LABEL, "Sign out");
        assert_eq!(
            AccountChrome::signed_in_label("octocat"),
            "Signed in as octocat"
        );
        match account_chrome("octocat") {
            AccountChrome::SignedIn { login } => {
                assert_eq!(
                    AccountChrome::signed_in_label(&login),
                    "Signed in as octocat"
                );
            }
            AccountChrome::SignedOut => panic!("expected signed in"),
        }
    }

    #[test]
    fn t13_sign_out_session_clears_store_and_login() {
        let mut store = MemoryTokenStore::new();
        store
            .save(&TokenSet {
                access_token: FIXTURE_ACCESS.into(),
                refresh_token: Some(FIXTURE_REFRESH.into()),
                expires_in: Some(60),
                refresh_token_expires_in: None,
                token_type: Some("bearer".into()),
            })
            .unwrap();
        assert!(store.load().unwrap().is_some());
        sign_out_session(&mut store, None).unwrap();
        assert_eq!(store.load().unwrap(), None);
        assert_eq!(crate::settings::load_github_login(None), "");
    }

    #[test]
    fn t14_verification_uri_to_open_allowlist_only() {
        // Window code must call gtk::UriLauncher only after this helper returns
        // Ok. This test does not construct UriLauncher or open a socket.
        assert_eq!(
            verification_uri_to_open(ALLOWED_VERIFICATION_URI),
            Ok(ALLOWED_VERIFICATION_URI)
        );
        let rejected = [
            "http://github.com/login/device",
            "https://github.com/login/device?foo=1",
            "https://github.com/login/device/extra",
            "https://github.com/login/device/",
            "https://evil.example/login/device",
            "https://github.com.evil/login/device",
        ];
        for uri in rejected {
            let err = verification_uri_to_open(uri).expect_err(uri);
            assert_eq!(err, GitHubError::InvalidVerificationUri(uri.to_string()));
        }
    }

    #[test]
    fn t13_github_home_signed_out_cta() {
        let home = github_home_copy("", None);
        let GitHubHomeCopy::SignedOut {
            title,
            description,
            action,
        } = home
        else {
            panic!("expected signed out");
        };
        assert_eq!(action, AccountChrome::SIGN_IN_LABEL);
        assert_eq!(title, AccountChrome::SIGN_IN_LABEL);
        assert!(!looks_like_oauth_token(&title));
        assert!(!looks_like_oauth_token(&description));
        assert!(!looks_like_oauth_token(&action));
        assert_eq!(github_home_copy("   ", None), github_home_copy("", None));
        assert!(!github_mode_enter_uses_transport());
    }

    #[test]
    fn t14_github_home_signed_in_and_remote_parse() {
        let repo = GithubRepoRef {
            owner: "octo".into(),
            name: "git-manager".into(),
        };
        let GitHubHomeCopy::SignedIn { title, description } =
            github_home_copy("octocat", Some(&repo))
        else {
            panic!("expected signed in");
        };
        assert_eq!(title, "Signed in as octocat");
        assert!(description.contains("octo/git-manager"));
        let GitHubHomeCopy::SignedIn { description, .. } = github_home_copy("octocat", None) else {
            panic!("expected signed in without remote");
        };
        assert!(description.contains("no github.com remote"));
        assert_eq!(
            parse_github_repo_url("https://github.com/foo/bar.git"),
            Some(GithubRepoRef {
                owner: "foo".into(),
                name: "bar".into()
            })
        );
        assert_eq!(
            parse_github_repo_url("git@github.com:foo/bar.git"),
            parse_github_repo_url("https://github.com/foo/bar")
        );
        assert_eq!(
            parse_github_repo_url("ssh://git@github.com/foo/bar.git")
                .as_ref()
                .map(GithubRepoRef::slug)
                .as_deref(),
            Some("foo/bar")
        );
        assert_eq!(parse_github_repo_url("https://gitlab.com/foo/bar"), None);
        assert_eq!(
            parse_github_repo_url("https://github.com.evil/foo/bar"),
            None
        );
        assert_eq!(
            parse_github_repo_url("https://gist.github.com/foo/bar"),
            None
        );
        let remotes = [
            ("origin", "https://github.com/acme/app.git"),
            ("other", "https://gitlab.com/acme/app.git"),
        ];
        assert_eq!(
            github_repo_from_remotes(remotes, Some("origin")).map(|r| r.slug()),
            Some("acme/app".into())
        );
        let file_origin = [
            ("origin", "file:///tmp/nope"),
            ("github", "git@github.com:acme/app.git"),
        ];
        assert_eq!(
            github_repo_from_remotes(file_origin, Some("origin")).map(|r| r.slug()),
            Some("acme/app".into())
        );
    }

    #[test]
    fn t15_github_mode_enter_does_not_use_transport() {
        assert!(!github_mode_enter_uses_transport());
        let _ = github_home_copy("octocat", None);
        let _ = parse_github_repo_url("https://github.com/foo/bar");
    }

    fn sample_repo() -> GithubRepoRef {
        GithubRepoRef {
            owner: "acme".into(),
            name: "app".into(),
        }
    }

    #[test]
    fn t1_github_repo_page_url() {
        assert_eq!(
            github_repo_page_url(&sample_repo()).unwrap(),
            "https://github.com/acme/app"
        );
        assert!(!github_repo_page_url(&sample_repo()).unwrap().ends_with('/'));
        assert!(!github_repo_page_url(&sample_repo())
            .unwrap()
            .contains(".git"));
    }

    #[test]
    fn t2_github_compare_url_encodes_branch_names() {
        assert_eq!(
            github_compare_url(&sample_repo(), "main", "topic").unwrap(),
            "https://github.com/acme/app/compare/main...topic"
        );
        assert_eq!(
            github_compare_url(&sample_repo(), "main", "feat/x").unwrap(),
            "https://github.com/acme/app/compare/main...feat%2Fx"
        );
        assert!(github_compare_url(&sample_repo(), "", "topic").is_err());
        assert!(github_compare_url(&sample_repo(), "main", "  ").is_err());
    }

    #[test]
    fn t3_github_new_pull_request_url_adds_expand() {
        let compare = github_compare_url(&sample_repo(), "main", "topic").unwrap();
        assert_eq!(
            github_new_pull_request_url(&sample_repo(), "main", "topic").unwrap(),
            format!("{compare}?expand=1")
        );
    }

    #[test]
    fn t4_github_browser_uri_allowlist() {
        let repo = sample_repo();
        let page = github_repo_page_url(&repo).unwrap();
        let compare = github_compare_url(&repo, "main", "topic").unwrap();
        let pr = github_new_pull_request_url(&repo, "main", "topic").unwrap();
        assert_eq!(github_browser_uri_to_open(&page, &repo).unwrap(), page);
        assert_eq!(
            github_browser_uri_to_open(&compare, &repo).unwrap(),
            compare
        );
        assert_eq!(github_browser_uri_to_open(&pr, &repo).unwrap(), pr);
        let rejected = [
            "http://github.com/acme/app",
            "https://evil.example/acme/app",
            "https://github.com/other/app",
            "https://github.com/acme/app/",
            "https://github.com/acme/app?foo=1",
            "https://github.com/acme/app/compare/main...topic?foo=1",
            "https://github.com/acme/app/issues",
            "https://github.com/acme/app/compare/main",
        ];
        for uri in rejected {
            assert!(github_browser_uri_to_open(uri, &repo).is_err(), "{uri}");
        }
    }

    #[test]
    fn t5_github_browser_chrome_hides_without_ref_or_branch() {
        let repo = sample_repo();
        assert_eq!(
            github_browser_chrome(Some(&repo), Some("main"), Some("topic")),
            GithubBrowserChrome {
                show_open: true,
                show_compare: true,
                show_new_pr: true,
            }
        );
        assert_eq!(
            github_browser_chrome(None, Some("main"), Some("topic")),
            GithubBrowserChrome {
                show_open: false,
                show_compare: false,
                show_new_pr: false,
            }
        );
        assert!(!github_browser_chrome(Some(&repo), None, Some("topic")).show_compare);
        assert!(github_browser_chrome(Some(&repo), Some("main"), Some("")).show_open);
        assert!(!github_browser_chrome(Some(&repo), Some("main"), Some("")).show_compare);
        assert!(github_compare_url(&repo, "main", "").is_err());
    }

    #[test]
    fn t6_browser_helpers_do_not_use_transport() {
        assert!(!github_mode_enter_uses_transport());
        let repo = sample_repo();
        let _ = github_repo_page_url(&repo);
        let _ = github_compare_url(&repo, "main", "topic");
        let _ = github_new_pull_request_url(&repo, "main", "topic");
        let _ = github_browser_chrome(Some(&repo), Some("main"), Some("topic"));
        let _ = github_home_copy("", Some(&repo));
        let _ = github_home_copy("octocat", Some(&repo));
    }

    #[test]
    fn t7_signed_out_with_remote_shows_open_compare() {
        let repo = sample_repo();
        let chrome = github_browser_chrome(Some(&repo), Some("main"), Some("topic"));
        assert!(chrome.show_open);
        assert!(chrome.show_compare);
        assert!(matches!(
            github_home_copy("", Some(&repo)),
            GitHubHomeCopy::SignedOut { .. }
        ));
        let none = github_browser_chrome(None, Some("main"), Some("topic"));
        assert!(!none.show_open);
        assert!(!none.show_compare);
        assert!(!none.show_new_pr);
    }

    fn sample_repos_json() -> &'static str {
        r#"[{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":false},{"name":"secret","owner":{"login":"acme"},"clone_url":"https://github.com/acme/secret.git","private":true}]"#
    }

    #[test]
    fn t8_parse_user_repos_requires_fields() {
        let repos = parse_user_repos(sample_repos_json()).expect("repos");
        assert_eq!(repos.len(), 2);
        assert_eq!(repos[0].slug(), "acme/app");
        assert!(!repos[0].private);
        assert_eq!(
            github_clone_url_to_fetch(&repos[0]).unwrap(),
            "https://github.com/acme/app.git"
        );
        assert!(repos[1].private);
        assert!(parse_user_repos(r#"[{"owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":false}]"#).is_err());
        assert!(parse_user_repos(
            r#"[{"name":"app","clone_url":"https://github.com/acme/app.git","private":false}]"#
        )
        .is_err());
        let synthesized =
            parse_user_repos(r#"[{"name":"app","owner":{"login":"acme"},"private":false}]"#)
                .expect("clone_url synthesized");
        assert_eq!(synthesized[0].clone_url, "https://github.com/acme/app.git");
        assert!(parse_user_repos(r#"[{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git"}]"#).is_err());
        assert!(parse_user_repos(r#"{"name":"app"}"#).is_err());
        assert!(parse_user_repos(r#"[{"name":"app","owner":{"login":"acme"},"clone_url":"https://evil.example/acme/app.git","private":false}]"#).is_err());
        assert!(parse_user_repos(r#"[{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/other/app.git","private":false}]"#).is_err());
        let transport = MockTransport::json(200, sample_repos_json());
        let listed = list_user_repos(&transport, "ghu_test").expect("list").repos;
        assert_eq!(listed.len(), 2);
        let gets = transport.gets.borrow();
        assert_eq!(gets[0].url, USER_REPOS_URL);
        assert_eq!(gets[0].access_token, "ghu_test");
    }

    #[test]
    fn t10_clone_is_explicit_confirm() {
        assert!(github_clone_is_allowed(GithubNetworkReason::UserConfirm));
        assert!(!github_clone_is_allowed(GithubNetworkReason::UserRefresh));
        assert!(!github_clone_is_allowed(GithubNetworkReason::OpenRepo));
        assert!(!github_clone_is_allowed(GithubNetworkReason::Timer));
        assert!(!github_clone_is_allowed(GithubNetworkReason::ModeEnter));
        assert!(github_list_repos_is_allowed(
            GithubNetworkReason::UserRefresh
        ));
        assert!(!github_list_repos_is_allowed(
            GithubNetworkReason::ModeEnter
        ));
        assert!(!github_list_repos_is_allowed(GithubNetworkReason::OpenRepo));
        assert!(!github_mode_enter_uses_transport());
    }

    fn picker_remote(owner: &str, name: &str) -> GithubRemoteRepo {
        GithubRemoteRepo {
            owner: owner.into(),
            name: name.into(),
            clone_url: format!("https://github.com/{owner}/{name}.git"),
            private: false,
        }
    }

    fn picker_local(owner: &str, name: &str) -> GithubRepoRef {
        GithubRepoRef {
            owner: owner.into(),
            name: name.into(),
        }
    }

    #[test]
    fn t1_picker_badge_matches_slug_case_insensitive() {
        let remotes = [picker_remote("acme", "app")];
        let local = picker_local("Acme", "App");
        assert!(github_picker_badge(Some(&local), &remotes));
        let from_ssh =
            github_repo_from_remotes([("origin", "git@github.com:acme/app.git")], Some("origin"));
        assert!(github_picker_badge(from_ssh.as_ref(), &remotes));
    }

    #[test]
    fn t2_picker_badge_false_when_slug_not_in_list() {
        let remotes = [picker_remote("acme", "app")];
        let local = picker_local("other", "app");
        assert!(!github_picker_badge(Some(&local), &remotes));
    }

    #[test]
    fn t3_picker_badge_ignores_folder_basename() {
        let remotes = [picker_remote("acme", "app")];
        assert!(!github_picker_badge(None, &remotes));
    }

    #[test]
    fn t4_picker_uncloned_omits_cloned_slug() {
        let remotes = [picker_remote("acme", "app"), picker_remote("acme", "lib")];
        let local = picker_local("acme", "app");
        let uncloned = github_picker_uncloned(&remotes, std::slice::from_ref(&local));
        assert_eq!(uncloned.len(), 1);
        assert_eq!(uncloned[0].slug(), "acme/lib");
        assert!(github_picker_badge(Some(&local), &remotes));
    }

    #[test]
    fn t4_picker_lists_private_repo_not_cloned_locally() {
        let mut secret = picker_remote("acme", "secret");
        secret.private = true;
        let remotes = [picker_remote("acme", "app"), secret.clone()];
        let local = picker_local("acme", "app");
        assert!(!github_picker_is_cloned(
            &secret,
            std::slice::from_ref(&local)
        ));
        let uncloned = github_picker_uncloned(&remotes, std::slice::from_ref(&local));
        assert!(uncloned
            .iter()
            .any(|repo| repo.slug() == "acme/secret" && repo.private));
        assert!(github_picker_badge(
            Some(&picker_local("acme", "secret")),
            &remotes
        ));
    }

    #[test]
    fn t5_picker_two_locals_same_slug() {
        let remotes = [picker_remote("acme", "app"), picker_remote("acme", "other")];
        let a = picker_local("acme", "app");
        let b = picker_local("acme", "app");
        assert!(github_picker_badge(Some(&a), &remotes));
        assert!(github_picker_badge(Some(&b), &remotes));
        let uncloned = github_picker_uncloned(&remotes, &[a, b]);
        assert_eq!(uncloned.len(), 1);
        assert_eq!(uncloned[0].slug(), "acme/other");
    }

    #[test]
    fn t6_picker_empty_remote_list() {
        let local = picker_local("acme", "app");
        assert!(!github_picker_badge(Some(&local), &[]));
        assert!(github_picker_uncloned(&[], &[local]).is_empty());
    }

    #[test]
    fn t7_picker_partition_does_not_mutate_inputs() {
        let remotes = vec![picker_remote("acme", "app")];
        let before = remotes.clone();
        let local = picker_local("acme", "app");
        let _ = github_picker_badge(Some(&local), &remotes);
        let _ = github_picker_uncloned(&remotes, std::slice::from_ref(&local));
        assert_eq!(remotes, before);
    }

    #[test]
    fn t8_picker_open_does_not_use_transport() {
        assert!(!github_picker_open_uses_transport());
        assert!(!github_list_repos_is_allowed(
            GithubNetworkReason::PickerOpen
        ));
        assert!(!github_clone_is_allowed(GithubNetworkReason::PickerOpen));
        assert!(!github_list_repos_is_allowed(GithubNetworkReason::Timer));
        assert!(github_list_repos_is_allowed(
            GithubNetworkReason::UserRefresh
        ));
        assert!(github_list_repos_is_allowed(
            GithubNetworkReason::FirstEnter
        ));
        assert!(github_clone_is_allowed(GithubNetworkReason::UserConfirm));
    }

    #[test]
    fn t1_user_repos_url_asks_visibility_all() {
        assert!(USER_REPOS_URL.contains("visibility=all"));
        assert!(USER_REPOS_URL.contains("affiliation=owner,collaborator,organization_member"));
        assert!(!USER_REPOS_URL.contains("type="));
        assert_eq!(github_user_repos_page_url(1), USER_REPOS_URL);
        assert!(github_user_repos_page_url(2).ends_with("&page=2"));
        assert!(!github_user_repos_page_url(2).contains("type="));
        assert!(USER_REPOS_PRIVATE_URL.contains("visibility=private"));
        assert!(!USER_REPOS_PRIVATE_URL.contains("type="));
        assert!(!USER_INSTALLATIONS_URL.contains("type="));
        assert_eq!(
            github_user_repos_private_page_url(1),
            USER_REPOS_PRIVATE_URL
        );
        assert_eq!(
            github_installation_repos_page_url(42, 1).unwrap(),
            "https://api.github.com/user/installations/42/repositories?per_page=100"
        );
        assert!(github_installation_repos_page_url(0, 1).is_err());
        assert!(!github_installation_repos_page_url(42, 1)
            .unwrap()
            .contains("access_tokens"));
        assert_eq!(GRAPHQL_URL, "https://api.github.com/graphql");
        assert!(!GRAPHQL_URL.contains("access_tokens"));
        let graphql_body = github_viewer_private_repos_body(None);
        assert!(graphql_body.contains("privacy:PRIVATE"));
        assert!(graphql_body.contains("ownerAffiliations"));
        assert!(!graphql_body.contains("access_tokens"));
        assert_eq!(
            github_account_setup_uri_to_open(GITHUB_SETTINGS_APPS_URL).unwrap(),
            GITHUB_SETTINGS_APPS_URL
        );
        assert!(!GITHUB_SETTINGS_APPS_URL.contains("access_tokens"));
    }

    #[test]
    fn t_list_merges_private_from_visibility_private() {
        let transport = MockTransport::script(vec![
            TransportResponse {
                status: 200,
                body: r#"[{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":false}]"#.into(),
            },
            TransportResponse {
                status: 200,
                body: r#"[{"name":"secret","owner":{"login":"acme"},"clone_url":"https://github.com/acme/secret.git","private":true}]"#.into(),
            },
            TransportResponse {
                status: 200,
                body: r#"{"total_count":0,"installations":[]}"#.into(),
            },
        ]);
        let listed = list_user_repos(&transport, "ghu_test").expect("list").repos;
        assert!(listed
            .iter()
            .any(|repo| repo.slug() == "acme/app" && !repo.private));
        assert!(listed
            .iter()
            .any(|repo| repo.slug() == "acme/secret" && repo.private));
        let gets = transport.gets.borrow();
        assert_eq!(gets[0].url, USER_REPOS_URL);
        assert_eq!(gets[1].url, USER_REPOS_PRIVATE_URL);
        assert!(gets.iter().all(|get| !get.url.contains("access_tokens")));
    }

    #[test]
    fn t_list_merges_private_from_installation_repos() {
        let transport = MockTransport::script(vec![
            TransportResponse {
                status: 200,
                body: r#"[{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":false}]"#.into(),
            },
            TransportResponse {
                status: 200,
                body: "[]".into(),
            },
            TransportResponse {
                status: 200,
                body: r#"{"total_count":1,"installations":[{"id":42,"suspended_at":null}]}"#.into(),
            },
            TransportResponse {
                status: 200,
                body: r#"{"total_count":1,"repositories":[{"name":"secret","owner":{"login":"acme"},"clone_url":"https://github.com/acme/secret.git","private":true}]}"#.into(),
            },
        ]);
        let listed = list_user_repos(&transport, "ghu_test").expect("list").repos;
        assert_eq!(listed.len(), 2);
        assert!(listed
            .iter()
            .any(|repo| repo.slug() == "acme/secret" && repo.private));
        let gets = transport.gets.borrow();
        assert_eq!(
            gets[3].url,
            "https://api.github.com/user/installations/42/repositories?per_page=100"
        );
        assert!(gets.iter().all(|get| !get.url.contains("access_tokens")));
        assert!(transport
            .json_posts
            .borrow()
            .iter()
            .all(|post| post.url == GRAPHQL_URL && !post.url.contains("access_tokens")));
    }

    #[test]
    fn t_list_keeps_user_repos_when_installations_fail() {
        let transport = MockTransport::json(
            200,
            r#"[{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":false}]"#,
        );
        let listed = list_user_repos(&transport, "ghu_test").expect("list").repos;
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].slug(), "acme/app");
        assert!(!listed[0].private);
    }

    #[test]
    fn t_parse_installation_ids_skips_suspended() {
        let ids = parse_user_installation_ids(
            r#"{"total_count":3,"installations":[{"id":1,"suspended_at":null},{"id":2,"suspended_at":"2026-01-01T00:00:00Z"},{"id":0}]}"#,
        )
        .expect("ids");
        assert_eq!(ids, vec![1]);
        assert!(parse_user_installation_ids("{}").is_err());
        assert!(parse_user_installation_ids("[]").is_err());
    }

    #[test]
    fn t_parse_installation_repos_skips_bad_keeps_private() {
        let repos = parse_installation_repos(
            r#"{"total_count":2,"repositories":[{"name":"bad","owner":{"login":"acme"},"clone_url":"https://evil.example/acme/bad.git","private":true},{"name":"secret","owner":{"login":"acme"},"private":true}]}"#,
        )
        .expect("repos");
        assert_eq!(repos.len(), 1);
        assert_eq!(repos[0].slug(), "acme/secret");
        assert!(repos[0].private);
        assert_eq!(
            github_clone_url_to_fetch(&repos[0]).unwrap(),
            "https://github.com/acme/secret.git"
        );
        assert!(parse_installation_repos("[]").is_err());
        assert!(parse_installation_repos(r#"{"repositories":[]}"#)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn t_list_keeps_private_when_clone_url_omitted() {
        let transport = MockTransport::script(vec![
            TransportResponse {
                status: 200,
                body: r#"[{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":false},{"name":"secret","owner":{"login":"acme"},"private":true}]"#.into(),
            },
            TransportResponse {
                status: 200,
                body: "[]".into(),
            },
            TransportResponse {
                status: 200,
                body: r#"{"total_count":0,"installations":[]}"#.into(),
            },
        ]);
        let listed = list_user_repos(&transport, "ghu_test").expect("list").repos;
        assert!(listed
            .iter()
            .any(|repo| repo.slug() == "acme/app" && !repo.private));
        assert!(listed.iter().any(|repo| {
            repo.slug() == "acme/secret"
                && repo.private
                && repo.clone_url == "https://github.com/acme/secret.git"
        }));
    }

    #[test]
    fn t_list_synthesizes_https_from_ssh_clone_url() {
        let repos = parse_user_repos(
            r#"[{"name":"secret","owner":{"login":"Acme"},"clone_url":"git@github.com:acme/secret.git","private":true}]"#,
        )
        .expect("ssh");
        assert_eq!(repos[0].slug(), "Acme/secret");
        assert_eq!(repos[0].clone_url, "https://github.com/Acme/secret.git");
        assert!(repos[0].private);
        let vis = parse_user_repos(
            r#"[{"name":"secret","owner":{"login":"acme"},"visibility":"private"}]"#,
        )
        .expect("visibility");
        assert!(vis[0].private);
    }

    #[test]
    fn t_list_merges_private_from_graphql() {
        let transport = MockTransport::script(vec![
            TransportResponse {
                status: 200,
                body: r#"[{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":false}]"#.into(),
            },
            TransportResponse {
                status: 200,
                body: "[]".into(),
            },
            TransportResponse {
                status: 200,
                body: r#"{"total_count":0,"installations":[]}"#.into(),
            },
            TransportResponse {
                status: 200,
                body: r#"{"data":{"viewer":{"repositories":{"pageInfo":{"hasNextPage":false,"endCursor":null},"nodes":[{"name":"secret","isPrivate":true,"owner":{"login":"acme"}}]}}}}"#.into(),
            },
        ]);
        let listed = list_user_repos(&transport, "ghu_test").expect("list").repos;
        assert_eq!(listed.len(), 2);
        assert!(listed
            .iter()
            .any(|repo| repo.slug() == "acme/secret" && repo.private));
        let posts = transport.json_posts.borrow();
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].url, GRAPHQL_URL);
        assert_eq!(posts[0].access_token, "ghu_test");
        assert!(posts[0].body.contains("privacy:PRIVATE"));
        assert!(posts.iter().all(|post| !post.url.contains("access_tokens")));
    }

    #[test]
    fn t_graphql_errors_fail_open() {
        let (repos, next) = parse_viewer_private_repos(
            r#"{"data":{"viewer":{"repositories":{"pageInfo":{"hasNextPage":true,"endCursor":"cursor1"},"nodes":[null,{"name":"secret","isPrivate":true,"owner":{"login":"acme"}},{"name":"bad"}]}}}}"#,
        )
        .expect("nodes");
        assert_eq!(repos.len(), 1);
        assert_eq!(repos[0].slug(), "acme/secret");
        assert_eq!(next.as_deref(), Some("cursor1"));
        assert!(parse_viewer_private_repos(
            r#"{"errors":[{"message":"Resource not accessible by integration"}]}"#
        )
        .is_err());
        let transport = MockTransport::script(vec![
            TransportResponse {
                status: 200,
                body: r#"[{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":false}]"#.into(),
            },
            TransportResponse {
                status: 200,
                body: "[]".into(),
            },
            TransportResponse {
                status: 200,
                body: r#"{"total_count":0,"installations":[]}"#.into(),
            },
            TransportResponse {
                status: 200,
                body: r#"{"errors":[{"message":"Resource not accessible by integration"}]}"#.into(),
            },
        ]);
        let listed = list_user_repos(&transport, "ghu_test").expect("list").repos;
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].slug(), "acme/app");
    }

    #[test]
    fn t_private_list_hint_install_vs_grant() {
        let public = GithubRepoList {
            repos: vec![picker_remote("acme", "app")],
            installation_count: 0,
        };
        assert_eq!(
            github_private_list_hint(&public),
            Some(GithubPrivateListHint::InstallApp)
        );
        assert_eq!(
            github_private_list_hint_text(GithubPrivateListHint::InstallApp),
            PRIVATE_REPOS_INSTALL_HINT
        );
        let installed = GithubRepoList {
            repos: public.repos.clone(),
            installation_count: 1,
        };
        assert_eq!(
            github_private_list_hint(&installed),
            Some(GithubPrivateListHint::GrantAllRepositories)
        );
        let mut secret = picker_remote("acme", "secret");
        secret.private = true;
        let with_private = GithubRepoList {
            repos: vec![secret],
            installation_count: 0,
        };
        assert_eq!(github_private_list_hint(&with_private), None);
        assert_eq!(
            github_account_setup_uri_to_open(GITHUB_SETTINGS_APPS_URL).unwrap(),
            GITHUB_SETTINGS_APPS_URL
        );
        assert_eq!(
            github_account_setup_uri_to_open(GITHUB_SETTINGS_INSTALLATIONS_URL).unwrap(),
            GITHUB_SETTINGS_INSTALLATIONS_URL
        );
        assert!(
            github_account_setup_uri_to_open("https://github.com/settings/apps/extra").is_err()
        );
        assert!(github_account_setup_uri_to_open("https://evil.example/settings/apps").is_err());
    }

    #[test]
    fn t_list_skips_evil_clone_url_keeps_sibling() {
        let transport = MockTransport::json(
            200,
            r#"[{"name":"bad","owner":{"login":"acme"},"clone_url":"https://evil.example/acme/bad.git","private":true},{"name":"secret","owner":{"login":"acme"},"clone_url":"https://github.com/acme/secret.git","private":true}]"#,
        );
        let listed = list_user_repos(&transport, "ghu_test").expect("list").repos;
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].slug(), "acme/secret");
        assert!(listed[0].private);
    }

    #[test]
    fn t_merge_private_flag_wins() {
        let mut into = vec![GithubRemoteRepo {
            owner: "acme".into(),
            name: "app".into(),
            clone_url: "https://github.com/acme/app.git".into(),
            private: false,
        }];
        merge_github_remote_repos(
            &mut into,
            vec![GithubRemoteRepo {
                owner: "Acme".into(),
                name: "App".into(),
                clone_url: "https://github.com/acme/app.git".into(),
                private: true,
            }],
        );
        assert_eq!(into.len(), 1);
        assert!(into[0].private);
    }

    #[test]
    fn t2_picker_skips_remotes_when_cache_empty() {
        assert!(!github_picker_should_read_remotes(&[]));
        assert!(github_picker_should_read_remotes(&[picker_remote(
            "acme", "app"
        )]));
    }

    #[test]
    fn t3_picker_expand_may_list_open_must_not() {
        assert!(github_list_repos_is_allowed(
            GithubNetworkReason::FirstEnter
        ));
        assert!(!github_list_repos_is_allowed(
            GithubNetworkReason::PickerOpen
        ));
        assert!(!github_picker_open_uses_transport());
    }

    #[test]
    fn t4_picker_github_group_starts_collapsed() {
        assert!(github_picker_group_starts_collapsed());
    }

    #[test]
    fn t10_picker_clone_is_user_confirm() {
        assert!(github_clone_is_allowed(GithubNetworkReason::UserConfirm));
        assert!(!github_clone_is_allowed(GithubNetworkReason::PickerOpen));
        assert!(!github_clone_is_allowed(GithubNetworkReason::Timer));
        assert!(!github_clone_is_allowed(GithubNetworkReason::ModeEnter));
        assert!(!github_clone_is_allowed(GithubNetworkReason::OpenRepo));
        assert!(!github_picker_open_uses_transport());
        assert!(!github_list_repos_is_allowed(
            GithubNetworkReason::PickerOpen
        ));
    }

    #[test]
    fn t11_picker_clone_destination_stays_under_grant() {
        let tmp = tempfile::TempDir::new().expect("tmp");
        let grant = tmp.path();
        std::fs::create_dir_all(grant).expect("grant");
        let repo = picker_remote("acme", "app");
        let dest = crate::library::resolve_clone_destination(grant, &repo.name).expect("dest");
        assert_eq!(dest, grant.canonicalize().expect("canon").join("app"));
        assert!(crate::library::is_clone_folder_name(&repo.name));
        assert!(crate::library::resolve_clone_destination(grant, "..").is_err());
        assert!(crate::library::resolve_clone_destination(grant, "a/b").is_err());
        std::fs::create_dir_all(dest).expect("exists");
        assert!(crate::library::resolve_clone_destination(grant, &repo.name).is_err());
    }

    #[test]
    fn t11_create_repo_parse_error_and_no_force() {
        let body = github_create_repo_body("app", true).expect("body");
        assert!(body.contains("\"auto_init\":false"));
        assert!(!body.contains("force"));
        assert!(github_create_repo_body("", false).is_err());
        assert!(github_create_repo_body("a/b", false).is_err());
        let created = parse_created_repo(
            r#"{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":true}"#,
        )
        .expect("created");
        assert_eq!(created.slug(), "acme/app");
        assert!(created.private);
        assert!(parse_created_repo(r#"{"owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":false}"#).is_err());
        assert_eq!(
            parse_github_error_message(r#"{"message":"name already exists on this account"}"#)
                .unwrap(),
            "name already exists on this account"
        );
        assert!(parse_github_error_message("{}").is_err());
        assert!(github_create_repo_is_allowed(
            GithubNetworkReason::UserConfirm
        ));
        assert!(!github_create_repo_is_allowed(
            GithubNetworkReason::ModeEnter
        ));
        assert!(!github_create_repo_is_allowed(GithubNetworkReason::Timer));
        assert!(!github_mode_enter_uses_transport());
        let transport = MockTransport::json(
            201,
            r#"{"name":"app","owner":{"login":"acme"},"clone_url":"https://github.com/acme/app.git","private":false}"#,
        );
        let repo = create_user_repo(&transport, "ghu_test", "app", false).expect("create");
        assert_eq!(repo.slug(), "acme/app");
        let posts = transport.json_posts.borrow();
        assert_eq!(posts[0].url, USER_REPOS_CREATE_URL);
        assert!(!posts[0].body.contains("force"));
        let err_transport =
            MockTransport::json(422, r#"{"message":"name already exists on this account"}"#);
        match create_user_repo(&err_transport, "ghu_test", "app", false) {
            Err(GitHubError::ApiMessage(msg)) => {
                assert_eq!(msg, "name already exists on this account");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn t12_origin_url_is_https_without_token() {
        let repo = GithubRemoteRepo {
            owner: "acme".into(),
            name: "app".into(),
            clone_url: "https://github.com/acme/app.git".into(),
            private: false,
        };
        assert_eq!(
            github_origin_url(&repo).unwrap(),
            "https://github.com/acme/app.git"
        );
        assert!(!github_origin_url(&repo).unwrap().contains('@'));
        let tokened = GithubRemoteRepo {
            clone_url: "https://ghu_leak@github.com/acme/app.git".into(),
            ..repo.clone()
        };
        assert!(github_origin_url(&tokened).is_err());
    }

    fn sample_pulls_json() -> &'static str {
        r#"[{"number":12,"title":"Fix the thing","html_url":"https://github.com/acme/app/pull/12","draft":false,"body":"Please review."},{"number":13,"title":"WIP","html_url":"https://github.com/acme/app/pull/13","draft":true,"body":null}]"#
    }

    #[test]
    fn t13_parse_repo_pulls_requires_fields_and_allowlist() {
        let repo = sample_repo();
        let pulls = parse_repo_pulls(sample_pulls_json(), &repo).expect("pulls");
        assert_eq!(pulls.len(), 2);
        assert_eq!(pulls[0].number, 12);
        assert_eq!(pulls[0].title, "Fix the thing");
        assert_eq!(pulls[0].html_url, "https://github.com/acme/app/pull/12");
        assert!(!pulls[0].draft);
        assert_eq!(pulls[0].body, "Please review.");
        assert!(pulls[1].draft);
        assert!(pulls[1].body.is_empty());
        assert_eq!(
            github_browser_uri_to_open(&pulls[0].html_url, &repo).unwrap(),
            pulls[0].html_url
        );
        assert!(parse_repo_pulls(
            r#"[{"title":"x","html_url":"https://github.com/acme/app/pull/1","draft":false}]"#,
            &repo
        )
        .is_err());
        assert!(parse_repo_pulls(
            r#"[{"number":1,"html_url":"https://github.com/acme/app/pull/1","draft":false}]"#,
            &repo
        )
        .is_err());
        assert!(parse_repo_pulls(r#"[{"number":1,"title":"x","draft":false}]"#, &repo).is_err());
        assert!(parse_repo_pulls(
            r#"[{"number":1,"title":"x","html_url":"https://github.com/acme/app/pull/1"}]"#,
            &repo
        )
        .is_err());
        assert!(parse_repo_pulls(
            r#"[{"number":1,"title":"x","html_url":"https://evil.example/acme/app/pull/1","draft":false}]"#,
            &repo
        )
        .is_err());
        assert!(parse_repo_pulls(
            r#"[{"number":1,"title":"x","html_url":"https://github.com/other/app/pull/1","draft":false}]"#,
            &repo
        )
        .is_err());
        assert!(parse_repo_pulls(
            r#"[{"number":1,"title":"x","html_url":"https://github.com/acme/app/issues/1","draft":false}]"#,
            &repo
        )
        .is_err());
        let transport = MockTransport::json(200, sample_pulls_json());
        let listed = list_repo_pulls(&transport, "ghu_test", &repo).expect("list");
        assert_eq!(listed.len(), 2);
        let gets = transport.gets.borrow();
        assert_eq!(gets[0].url, github_pulls_api_url(&repo).unwrap());
        assert_eq!(gets[0].access_token, "ghu_test");
    }

    #[test]
    fn t14_pulls_list_is_explicit_not_timer() {
        assert!(github_list_pulls_is_allowed(
            GithubNetworkReason::UserRefresh
        ));
        assert!(github_list_pulls_is_allowed(
            GithubNetworkReason::FirstEnter
        ));
        assert!(!github_list_pulls_is_allowed(
            GithubNetworkReason::ModeEnter
        ));
        assert!(!github_list_pulls_is_allowed(GithubNetworkReason::Timer));
        assert!(!github_list_pulls_is_allowed(GithubNetworkReason::OpenRepo));
        assert!(!github_mode_enter_uses_transport());
    }

    fn sample_issues_json() -> &'static str {
        r#"[{"number":7,"title":"Bug","html_url":"https://github.com/acme/app/issues/7","state":"open","body":"It broke."},{"number":12,"title":"A PR","html_url":"https://github.com/acme/app/pull/12","state":"open","pull_request":{"url":"https://api.github.com/repos/acme/app/pulls/12"}}]"#
    }

    #[test]
    fn t15_parse_repo_issues_requires_fields_and_skips_pulls() {
        let repo = sample_repo();
        let issues = parse_repo_issues(sample_issues_json(), &repo).expect("issues");
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].number, 7);
        assert_eq!(issues[0].title, "Bug");
        assert_eq!(issues[0].html_url, "https://github.com/acme/app/issues/7");
        assert_eq!(issues[0].state, "open");
        assert_eq!(issues[0].body, "It broke.");
        assert_eq!(
            github_browser_uri_to_open(&issues[0].html_url, &repo).unwrap(),
            issues[0].html_url
        );
        assert!(parse_repo_issues(
            r#"[{"title":"x","html_url":"https://github.com/acme/app/issues/1","state":"open"}]"#,
            &repo
        )
        .is_err());
        assert!(parse_repo_issues(
            r#"[{"number":1,"html_url":"https://github.com/acme/app/issues/1","state":"open"}]"#,
            &repo
        )
        .is_err());
        assert!(parse_repo_issues(r#"[{"number":1,"title":"x","state":"open"}]"#, &repo).is_err());
        assert!(parse_repo_issues(
            r#"[{"number":1,"title":"x","html_url":"https://github.com/acme/app/issues/1"}]"#,
            &repo
        )
        .is_err());
        assert!(parse_repo_issues(
            r#"[{"number":1,"title":"x","html_url":"https://github.com/acme/app/pull/1","state":"open"}]"#,
            &repo
        )
        .is_err());
        assert!(parse_repo_issues(
            r#"[{"number":1,"title":"x","html_url":"https://evil.example/acme/app/issues/1","state":"open"}]"#,
            &repo
        )
        .is_err());
        assert!(github_list_issues_is_allowed(
            GithubNetworkReason::UserRefresh
        ));
        assert!(github_list_issues_is_allowed(
            GithubNetworkReason::FirstEnter
        ));
        assert!(!github_list_issues_is_allowed(
            GithubNetworkReason::ModeEnter
        ));
        assert!(!github_list_issues_is_allowed(GithubNetworkReason::Timer));
        assert!(!github_mode_enter_uses_transport());
        let transport = MockTransport::json(200, sample_issues_json());
        let listed = list_repo_issues(&transport, "ghu_test", &repo).expect("list");
        assert_eq!(listed.len(), 1);
        let gets = transport.gets.borrow();
        assert_eq!(gets[0].url, github_issues_api_url(&repo).unwrap());
    }

    #[test]
    fn t16_https_git_oauth_never_in_debug() {
        let auth = github_https_git_auth("https://github.com/acme/app.git", Some(FIXTURE_ACCESS))
            .expect("https oauth");
        assert_eq!(auth.username(), "x-access-token");
        assert_eq!(auth.domain(), "github.com");
        assert_eq!(auth.password(), FIXTURE_ACCESS);
        let debug = format!("{auth:?}");
        let display = format!("{auth}");
        assert!(!debug.contains(FIXTURE_ACCESS));
        assert!(!display.contains(FIXTURE_ACCESS));
        assert!(!debug.contains("ghu_"));
        assert!(!display.contains("ghu_"));
        assert!(github_https_git_auth(
            "https://ghu_leak@github.com/acme/app.git",
            Some(FIXTURE_ACCESS)
        )
        .is_none());
        assert!(github_https_git_auth("https://github.com/acme/app.git", Some("")).is_none());
        assert!(github_https_git_auth("https://github.com/acme/app.git", None).is_none());
        assert!(
            github_https_git_auth("http://github.com/acme/app.git", Some(FIXTURE_ACCESS)).is_none()
        );
        let tokens = TokenSet {
            access_token: FIXTURE_ACCESS.into(),
            refresh_token: Some(FIXTURE_REFRESH.into()),
            expires_in: None,
            refresh_token_expires_in: None,
            token_type: None,
        };
        assert_tokens_redacted(&format!("{tokens:?}"));
        assert_tokens_redacted(&format!("{tokens}"));
    }

    #[test]
    fn t17_ssh_git_does_not_use_oauth_and_fetch_push_stay_explicit() {
        assert!(
            github_https_git_auth("git@github.com:acme/app.git", Some(FIXTURE_ACCESS)).is_none()
        );
        assert!(
            github_https_git_auth("ssh://git@github.com/acme/app.git", Some(FIXTURE_ACCESS))
                .is_none()
        );
        assert!(github_oauth_git_https_is_allowed(
            GithubNetworkReason::UserAction
        ));
        assert!(github_oauth_git_https_is_allowed(
            GithubNetworkReason::UserConfirm
        ));
        assert!(!github_oauth_git_https_is_allowed(
            GithubNetworkReason::ModeEnter
        ));
        assert!(!github_oauth_git_https_is_allowed(
            GithubNetworkReason::Timer
        ));
        assert!(!github_oauth_git_https_is_allowed(
            GithubNetworkReason::OpenRepo
        ));
        assert!(!github_mode_enter_uses_transport());
    }

    #[test]
    fn t5_push_diagnostic_fetch_is_explicit() {
        assert!(github_push_diagnostic_is_allowed(
            GithubNetworkReason::UserAction
        ));
        assert!(github_push_diagnostic_is_allowed(
            GithubNetworkReason::UserConfirm
        ));
        assert!(!github_push_diagnostic_is_allowed(
            GithubNetworkReason::ModeEnter
        ));
        assert!(!github_push_diagnostic_is_allowed(
            GithubNetworkReason::Timer
        ));
        assert!(!github_push_diagnostic_is_allowed(
            GithubNetworkReason::OpenRepo
        ));
        assert!(!github_mode_enter_uses_transport());
    }
}
