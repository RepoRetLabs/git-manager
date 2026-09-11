//! GitHub protocol leaf. Types and errors live in `mod.rs`.

use super::*;
use serde_json::{Map, Value};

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
