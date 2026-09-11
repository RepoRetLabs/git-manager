//! GitHub protocol leaf. Types and errors live in `mod.rs`.

use super::*;
use serde_json::Value;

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
