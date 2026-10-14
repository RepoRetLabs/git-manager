//! Clone from GitHub: line parser, anonymous public check, and the error
//! line copy (clone doc L65-66, L171). No token is read or sent here.

use super::*;
use gtk::gio;
use serde_json::Value;
use soup::prelude::*;

/// One problem with one numbered line in the Clone box.
// Clone step 11d removes this gate when the header button opens the panel.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloneLineProblem {
    /// Not an `https://github.com/owner/name` URL (SSH and scp forms too).
    NotGithubUrl,
    /// The anonymous check got 401, 403 or 404.
    NotPublic,
}

/// Parse one Clone line. HTTPS github.com only: `.git` and one trailing
/// slash are allowed. Userinfo, ports, `%`, `\`, query, fragment, extra
/// path segments, SSH, scp and `git://` forms are refused.
// Clone step 11d removes this gate when the header button opens the panel.
#[cfg(test)]
pub fn parse_clone_url(line: &str) -> Result<GithubRepoRef, CloneLineProblem> {
    let line = line.trim();
    let lower = line.to_ascii_lowercase();
    let rest = ["https://github.com/", "https://www.github.com/"]
        .iter()
        .find_map(|prefix| lower.starts_with(prefix).then(|| &line[prefix.len()..]))
        .ok_or(CloneLineProblem::NotGithubUrl)?;
    if rest
        .chars()
        .any(|c| matches!(c, '@' | '%' | '\\' | '?' | '#' | ':') || c.is_whitespace())
    {
        return Err(CloneLineProblem::NotGithubUrl);
    }
    let path = rest.strip_suffix('/').unwrap_or(rest);
    let path = path.strip_suffix(".git").unwrap_or(path);
    let mut parts = path.split('/');
    let (Some(owner), Some(name), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(CloneLineProblem::NotGithubUrl);
    };
    if !github_path_segment(owner) || !github_path_segment(name) {
        return Err(CloneLineProblem::NotGithubUrl);
    }
    Ok(GithubRepoRef {
        owner: owner.to_string(),
        name: name.to_string(),
    })
}

/// Numbered lines from the Clone box. Blank lines keep their number and
/// are skipped.
// Clone step 11d removes this gate when the header button opens the panel.
#[cfg(test)]
pub fn parse_clone_lines(text: &str) -> Vec<(usize, Result<GithubRepoRef, CloneLineProblem>)> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(index, line)| (index + 1, parse_clone_url(line)))
        .collect()
}

/// Anonymous HTTP answer: status, rate-limit header, body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnonResponse {
    pub status: u16,
    pub rate_limit_remaining: Option<u64>,
    pub body: String,
}

/// Anonymous `GET` with no Authorization header. Production is
/// [`AnonymousSoup3Lookup`] (Pull refresh). Tests use a fake.
pub trait AnonymousLookup {
    fn get_anonymous(&self, url: &str) -> Result<AnonResponse, GitHubError>;
}

/// Outcome of the public check for one line.
// Clone step 11d removes this gate when the header button opens the panel.
#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublicCheck {
    /// Public. Holds the canonical owner/name GitHub reports (renames).
    Public(GithubRepoRef),
    NotPublic,
    /// Anonymous API limit hit (403 or 429 with `X-RateLimit-Remaining: 0`).
    /// Panel copy: "GitHub is limiting checks right now. Try again in a few minutes."
    RateLimited,
    /// Network or unexpected status. Not reported as "isn't public".
    /// Panel copy: "Couldn't reach GitHub. Check your connection and try again."
    Unreachable(String),
}

/// `GET /repos/{owner}/{name}` with no credentials.
// Clone step 11d removes this gate when the header button opens the panel.
#[cfg(test)]
pub fn check_public(lookup: &(impl AnonymousLookup + ?Sized), repo: &GithubRepoRef) -> PublicCheck {
    let url = match github_repo_about_api_url(repo) {
        Ok(url) => url,
        Err(err) => return PublicCheck::Unreachable(err.to_string()),
    };
    let response = match lookup.get_anonymous(&url) {
        Ok(response) => response,
        Err(err) => return PublicCheck::Unreachable(err.to_string()),
    };
    match response.status {
        403 | 429 if response.rate_limit_remaining == Some(0) => PublicCheck::RateLimited,
        200 => canonical_public_repo(&response.body).map_or_else(
            || PublicCheck::Unreachable("unexpected body".into()),
            PublicCheck::Public,
        ),
        401 | 403 | 404 => PublicCheck::NotPublic,
        other => PublicCheck::Unreachable(format!("GitHub HTTP status {other}")),
    }
}

/// Production lookup (clone step 7c). Each call makes its own libsoup
/// session on the calling thread: no token store, no Authorization.
pub struct AnonymousSoup3Lookup;

/// The anonymous `GET`: GitHub JSON headers and never credentials.
pub fn anonymous_request(url: &str) -> Result<soup::Message, GitHubError> {
    let msg = soup::Message::new("GET", url)
        .map_err(|_| GitHubError::Transport("invalid request URL".into()))?;
    let Some(headers) = msg.request_headers() else {
        return Err(GitHubError::Transport("missing request headers".into()));
    };
    headers.replace("Accept", ACCEPT_GITHUB_JSON);
    headers.replace("X-GitHub-Api-Version", GITHUB_API_VERSION);
    Ok(msg)
}

/// Seconds before an anonymous lookup gives up (clone step 11b). A
/// timeout is a transport error, so a Pull refresh counts it as Skipped.
pub const ANON_LOOKUP_TIMEOUT_SECS: u32 = 5;

impl AnonymousLookup for AnonymousSoup3Lookup {
    fn get_anonymous(&self, url: &str) -> Result<AnonResponse, GitHubError> {
        get_anonymous_within(url, ANON_LOOKUP_TIMEOUT_SECS)
    }
}

/// The anonymous `GET` with an I/O timeout of `secs` seconds.
pub(super) fn get_anonymous_within(url: &str, secs: u32) -> Result<AnonResponse, GitHubError> {
    let msg = anonymous_request(url)?;
    let session = soup::Session::new();
    session.set_user_agent(&github_user_agent());
    session.set_timeout(secs);
    let bytes = session
        .send_and_read(&msg, gio::Cancellable::NONE)
        .map_err(|err| GitHubError::Transport(sanitize_error_text(&err.to_string())))?;
    let rate_limit_remaining = msg
        .response_headers()
        .and_then(|headers| headers.one("X-RateLimit-Remaining"))
        .and_then(|value| value.trim().parse().ok());
    Ok(AnonResponse {
        status: u16::try_from(msg.status_code()).unwrap_or(0),
        rate_limit_remaining,
        body: String::from_utf8_lossy(bytes.as_ref()).into_owned(),
    })
}

/// About text and stars from the anonymous `GET /repos/{owner}/{name}`
/// (clone step 8, doc L83). Any other answer, the rate limit included,
/// gives `(None, None)`: the clone still records its source (R8.4).
pub fn anonymous_about(
    lookup: &(impl AnonymousLookup + ?Sized),
    repo: &GithubRepoRef,
) -> (Option<String>, Option<u64>) {
    let Ok(url) = github_repo_about_api_url(repo) else {
        return (None, None);
    };
    let Ok(response) = lookup.get_anonymous(&url) else {
        return (None, None);
    };
    let value: Option<Value> = (response.status == 200)
        .then(|| serde_json::from_str(&response.body).ok())
        .flatten();
    let Some(value) = value else {
        return (None, None);
    };
    let about = value
        .get("description")
        .map(|text| text.as_str().unwrap_or_default().to_string());
    (about, value.get("stargazers_count").and_then(Value::as_u64))
}

// Clone step 11d removes this gate when the header button opens the panel.
#[cfg(test)]
fn canonical_public_repo(body: &str) -> Option<GithubRepoRef> {
    let value: Value = serde_json::from_str(body).ok()?;
    if value.get("private").and_then(Value::as_bool) != Some(false) {
        return None;
    }
    let full = value.get("full_name")?.as_str()?;
    let (owner, name) = full.split_once('/')?;
    (github_path_segment(owner) && github_path_segment(name)).then(|| GithubRepoRef {
        owner: owner.to_string(),
        name: name.to_string(),
    })
}

/// A step 1 anonymous clone that the host refused for credentials reads
/// as "isn't public" (public at check, private at clone).
// Clone step 11d removes this gate when the header button opens the panel.
#[cfg(test)]
pub fn clone_refused_as_not_public(message: &str) -> bool {
    message.contains(crate::git::ANON_CLONE_REFUSED)
}

/// The dialog error line (doc L171). One problem kind at a time: URL
/// errors are shown before any network check runs.
// Clone step 11d removes this gate when the header button opens the panel.
#[cfg(test)]
pub fn clone_lines_error_copy(lines: &[usize], problem: CloneLineProblem) -> Option<String> {
    let (last, rest) = lines.split_last()?;
    let list = if rest.is_empty() {
        format!("Line {last}")
    } else {
        let head: Vec<String> = rest.iter().map(ToString::to_string).collect();
        format!("Lines {} and {last}", head.join(", "))
    };
    let one = rest.is_empty();
    Some(match (problem, one) {
        (CloneLineProblem::NotGithubUrl, true) => format!("{list} is not a GitHub repository URL."),
        (CloneLineProblem::NotGithubUrl, false) => {
            format!("{list} are not GitHub repository URLs.")
        }
        (CloneLineProblem::NotPublic, true) => format!("{list} can't be found or isn't public."),
        (CloneLineProblem::NotPublic, false) => format!("{list} can't be found or aren't public."),
    })
}
