//! GitHub protocol leaf. Types and errors live in `mod.rs`.

use super::*;
use serde_json::{Map, Value};

/// `GET /user/orgs` logins the publish dialog can offer as Owner.
pub fn list_user_orgs(
    transport: &impl GitHubTransport,
    access_token: &str,
) -> Result<Vec<String>, GitHubError> {
    if access_token.is_empty() {
        return Err(GitHubError::MissingField("access_token"));
    }
    let response = transport.get_bearer(USER_ORGS_URL, access_token)?;
    match response.status {
        200 => parse_user_org_logins(&response.body),
        401 => Err(GitHubError::SessionInvalid),
        other => match parse_github_error_message(&response.body) {
            Ok(message) => Err(GitHubError::ApiMessage(message)),
            Err(_) => Err(GitHubError::HttpStatus(other)),
        },
    }
}

/// Organization `login` values that are GitHub path segments.
///
/// Sorted case-insensitively. A repeated login keeps the first spelling.
pub fn parse_user_org_logins(body: &str) -> Result<Vec<String>, GitHubError> {
    let rows = json_array(body)?;
    let mut logins = Vec::new();
    for row in rows {
        let Some(login) = row.get("login").and_then(Value::as_str) else {
            continue;
        };
        let login = login.trim();
        if github_path_segment(login) {
            logins.push(login.to_string());
        }
    }
    logins.sort_by(|left, right| left.to_ascii_lowercase().cmp(&right.to_ascii_lowercase()));
    logins.dedup_by(|left, right| left.eq_ignore_ascii_case(right));
    Ok(logins)
}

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

pub(crate) fn github_viewer_private_repos_body(after: Option<&str>) -> String {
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
        pushed_at_unix: None,
        can_push: github_repo_can_push(map),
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
            existing.can_push |= repo.can_push;
            if existing.pushed_at_unix.is_none() {
                existing.pushed_at_unix = repo.pushed_at_unix;
            }
        } else {
            into.push(repo);
        }
    }
}

fn github_remote_slug_eq(left: &GithubRemoteRepo, right: &GithubRemoteRepo) -> bool {
    left.owner.eq_ignore_ascii_case(&right.owner) && left.name.eq_ignore_ascii_case(&right.name)
}

/// Parse `GET /user/repos` JSON array (T8).
#[cfg(test)]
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

pub(crate) fn parse_user_repo_value(value: &Value) -> Result<GithubRemoteRepo, GitHubError> {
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
        pushed_at_unix: map
            .get("pushed_at")
            .and_then(Value::as_str)
            .and_then(github_iso8601_to_unix),
        can_push: github_repo_can_push(map),
    };
    github_clone_url_to_fetch(&repo)?;
    Ok(repo)
}

/// GitHub `pushed_at` (`YYYY-MM-DDTHH:MM:SSZ`). Missing or odd shapes: `None`.
#[must_use]
pub fn github_iso8601_to_unix(stamp: &str) -> Option<i64> {
    let stamp = stamp.trim();
    let stamp = stamp.strip_suffix('Z').unwrap_or(stamp);
    let (date, time) = stamp.split_once('T')?;
    let mut date = date.split('-');
    let year: i32 = date.next()?.parse().ok()?;
    let month: u32 = date.next()?.parse().ok()?;
    let day: u32 = date.next()?.parse().ok()?;
    let mut time = time.split(':');
    let hour: u32 = time.next()?.parse().ok()?;
    let minute: u32 = time.next()?.parse().ok()?;
    let second: u32 = time.next()?.split(['.', '+', '-']).next()?.parse().ok()?;
    ymd_hms_to_unix(year, month, day, hour, minute, second)
}

fn ymd_hms_to_unix(
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
) -> Option<i64> {
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400) as u32;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = (era as i64) * 146097 + i64::from(doe) - 719468;
    Some(days * 86400 + i64::from(hour) * 3600 + i64::from(minute) * 60 + i64::from(second))
}

/// REST `permissions.push`, or GraphQL `viewerPermission` of WRITE,
/// MAINTAIN, or ADMIN. Absent means this payload does not grant push.
pub(crate) fn github_repo_can_push(map: &Map<String, Value>) -> bool {
    if map
        .get("permissions")
        .and_then(Value::as_object)
        .and_then(|perms| perms.get("push"))
        .and_then(Value::as_bool)
        == Some(true)
    {
        return true;
    }
    matches!(
        map.get("viewerPermission").and_then(Value::as_str),
        Some("ADMIN" | "MAINTAIN" | "WRITE")
    )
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
            let candidate = GithubRemoteRepo::new(owner, name, url, false);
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
