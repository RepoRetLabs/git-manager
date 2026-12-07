//! GitHub protocol leaf. Types and errors live in `mod.rs`.

use super::*;
use serde_json::{Map, Value};

/// `GET` / `PATCH /repos/{owner}/{name}` for the signed-in account page.
pub fn github_repo_about_api_url(repo: &GithubRepoRef) -> Result<String, GitHubError> {
    if !github_path_segment(&repo.owner) || !github_path_segment(&repo.name) {
        return Err(GitHubError::InvalidBrowserUri(repo.slug()));
    }
    Ok(format!(
        "https://api.github.com/repos/{}/{}",
        repo.owner, repo.name
    ))
}

/// Public GitHub API URL for one exact branch ref.
pub fn github_branch_ref_api_url(
    repo: &GithubRepoRef,
    source_ref: &str,
) -> Result<String, GitHubError> {
    let repo_url = github_repo_about_api_url(repo)?;
    let Some(branch) = source_ref.strip_prefix("refs/heads/") else {
        return Err(GitHubError::InvalidBrowserUri(source_ref.to_string()));
    };
    if !git2::Reference::is_valid_name(source_ref) {
        return Err(GitHubError::InvalidBrowserUri(source_ref.to_string()));
    }
    let mut encoded = String::with_capacity(branch.len());
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for byte in branch.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~' | b'/') {
            encoded.push(char::from(byte));
        } else {
            encoded.push('%');
            encoded.push(char::from(HEX[usize::from(byte >> 4)]));
            encoded.push(char::from(HEX[usize::from(byte & 0x0f)]));
        }
    }
    Ok(format!("{repo_url}/git/ref/heads/{encoded}"))
}

/// Trim and truncate to GitHub's repository description limit (350 characters).
#[must_use]
pub fn github_clamp_repo_description(text: &str) -> String {
    text.trim().chars().take(REPO_DESCRIPTION_MAX).collect()
}

/// `PATCH /repos/…` JSON: `description` only (may be empty to clear).
pub fn github_update_repo_about_body(description: &str) -> String {
    let description = github_clamp_repo_description(description);
    serde_json::json!({ "description": description }).to_string()
}

/// Stars / Watching / Forks captions for the account page.
#[cfg(test)]
#[must_use]
pub fn github_repo_about_stats_copy(about: &GithubRepoAbout) -> (String, String, String) {
    (
        format!("{} Stars", about.stars),
        format!("{} Watching", about.watching),
        format!("{} Forks", about.forks),
    )
}

/// Whether `GET /repos/{owner}/{name}` found a repository (200 vs 404).
pub fn github_repo_name_exists(
    transport: &impl GitHubTransport,
    access_token: &str,
    repo: &GithubRepoRef,
) -> Result<bool, GitHubError> {
    if access_token.is_empty() {
        return Err(GitHubError::MissingField("access_token"));
    }
    let url = github_repo_about_api_url(repo)?;
    let response = transport.get_bearer(&url, access_token)?;
    match response.status {
        200 => Ok(true),
        404 => Ok(false),
        401 => Err(GitHubError::SessionInvalid),
        other => match parse_github_error_message(&response.body) {
            Ok(message) => Err(GitHubError::ApiMessage(message)),
            Err(_) => Err(GitHubError::HttpStatus(other)),
        },
    }
}

/// `GET /repos/…` with a bearer access token.
pub fn get_repo_about(
    transport: &impl GitHubTransport,
    access_token: &str,
    repo: &GithubRepoRef,
) -> Result<GithubRepoAbout, GitHubError> {
    if access_token.is_empty() {
        return Err(GitHubError::MissingField("access_token"));
    }
    let url = github_repo_about_api_url(repo)?;
    let response = transport.get_bearer(&url, access_token)?;
    match response.status {
        200 => parse_repo_about(&response.body),
        401 => Err(GitHubError::SessionInvalid),
        other => match parse_github_error_message(&response.body) {
            Ok(message) => Err(GitHubError::ApiMessage(message)),
            Err(_) => Err(GitHubError::HttpStatus(other)),
        },
    }
}

/// `PATCH /repos/…` description with a bearer access token.
pub fn update_repo_about(
    transport: &impl GitHubTransport,
    access_token: &str,
    repo: &GithubRepoRef,
    description: &str,
) -> Result<GithubRepoAbout, GitHubError> {
    if access_token.is_empty() {
        return Err(GitHubError::MissingField("access_token"));
    }
    let url = github_repo_about_api_url(repo)?;
    let body = github_update_repo_about_body(description);
    let response = transport.patch_json_bearer(&url, access_token, &body)?;
    match response.status {
        200 => parse_repo_about(&response.body),
        401 => Err(GitHubError::SessionInvalid),
        other => match parse_github_error_message(&response.body) {
            Ok(message) => Err(GitHubError::ApiMessage(message)),
            Err(_) => Err(GitHubError::HttpStatus(other)),
        },
    }
}

/// Parse `GET` / `PATCH /repos/…` JSON. Watching is `subscribers_count`,
/// never the legacy `watchers_count` alias for stars.
pub fn parse_repo_about(body: &str) -> Result<GithubRepoAbout, GitHubError> {
    let map = json_object(body)?;
    let stars =
        json_u64(&map, "stargazers_count").ok_or(GitHubError::MissingField("stargazers_count"))?;
    let forks = json_u64(&map, "forks_count").ok_or(GitHubError::MissingField("forks_count"))?;
    let watching = json_u64(&map, "subscribers_count").unwrap_or(0);
    Ok(GithubRepoAbout {
        description: github_clamp_repo_description(
            optional_string(&map, "description")
                .unwrap_or_default()
                .as_str(),
        ),
        stars,
        watching,
        forks,
        can_push: github_repo_can_push(&map),
    })
}

fn json_u64(map: &Map<String, Value>, key: &str) -> Option<u64> {
    map.get(key).and_then(Value::as_u64)
}
