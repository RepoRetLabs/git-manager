//! GitHub protocol leaf. Types and errors live in `mod.rs`.

use super::*;
use serde_json::Value;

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

/// `POST /user/repos` JSON: name, private, `auto_init: false`.
/// `description` is included only when non-empty after trim (T7). No force (T11).
pub fn github_create_repo_body(
    name: &str,
    private: bool,
    description: Option<&str>,
) -> Result<String, GitHubError> {
    github_create_repo_body_with_license(name, private, description, None)
}

/// Create JSON. `license_template` is set only for a known GitHub template key.
///
/// `auto_init` stays false so GitHub does not add a root commit before the
/// local history is pushed. A chosen license is still named here, and the
/// worktree `LICENSE` file is written before that push.
pub fn github_create_repo_body_with_license(
    name: &str,
    private: bool,
    description: Option<&str>,
    license_template: Option<&str>,
) -> Result<String, GitHubError> {
    let name = name.trim();
    if !github_path_segment(name) {
        return Err(GitHubError::InvalidBrowserUri(name.to_string()));
    }
    let mut body = serde_json::json!({
        "name": name,
        "private": private,
        "auto_init": false,
    });
    if let Some(description) = description
        .map(github_clamp_repo_description)
        .filter(|text| !text.is_empty())
    {
        body["description"] = serde_json::json!(description);
    }
    if let Some(template) = license_template
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        if !github_license_template_known(template) {
            return Err(GitHubError::ApiMessage(
                "unknown license template".to_string(),
            ));
        }
        body["license_template"] = serde_json::json!(template);
    }
    Ok(body.to_string())
}

/// Create URL. The signed-in user uses [`USER_REPOS_CREATE_URL`].
/// Any other path-segment owner uses `POST /orgs/{org}/repos`.
pub fn github_create_repo_url(owner: &str, login: &str) -> Result<String, GitHubError> {
    let owner = owner.trim();
    let login = login.trim();
    if owner.is_empty() || owner.eq_ignore_ascii_case(login) {
        return Ok(USER_REPOS_CREATE_URL.to_string());
    }
    if !github_path_segment(owner) {
        return Err(GitHubError::InvalidBrowserUri(owner.to_string()));
    }
    Ok(format!(
        "{ORG_REPOS_CREATE_PREFIX}{owner}{ORG_REPOS_CREATE_SUFFIX}"
    ))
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

/// `POST /user/repos` with a bearer access token (T11). No license template.
pub fn create_user_repo(
    transport: &impl GitHubTransport,
    access_token: &str,
    name: &str,
    private: bool,
    description: Option<&str>,
) -> Result<GithubRemoteRepo, GitHubError> {
    create_github_repo(
        transport,
        access_token,
        "",
        "",
        name,
        private,
        description,
        None,
    )
}

/// Create under `owner` (the signed-in user, or an organization).
///
/// `login` is the signed-in account. When `owner` matches it, or either is
/// empty, the post goes to [`USER_REPOS_CREATE_URL`].
pub fn create_github_repo(
    transport: &impl GitHubTransport,
    access_token: &str,
    owner: &str,
    login: &str,
    name: &str,
    private: bool,
    description: Option<&str>,
    license_template: Option<&str>,
) -> Result<GithubRemoteRepo, GitHubError> {
    if access_token.is_empty() {
        return Err(GitHubError::MissingField("access_token"));
    }
    let url = github_create_repo_url(owner, login)?;
    let template = license_template
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let body = if template.is_none() {
        github_create_repo_body(name, private, description)?
    } else {
        github_create_repo_body_with_license(name, private, description, template)?
    };
    let response = transport.post_json_bearer(&url, access_token, &body)?;
    match response.status {
        201 => parse_created_repo(&response.body),
        401 => Err(GitHubError::SessionInvalid),
        other => match parse_github_error_message(&response.body) {
            Ok(message) => Err(GitHubError::ApiMessage(message)),
            Err(_) => Err(GitHubError::HttpStatus(other)),
        },
    }
}
