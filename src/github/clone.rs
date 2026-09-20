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
    Ok(body.to_string())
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
    description: Option<&str>,
) -> Result<GithubRemoteRepo, GitHubError> {
    if access_token.is_empty() {
        return Err(GitHubError::MissingField("access_token"));
    }
    let body = github_create_repo_body(name, private, description)?;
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
