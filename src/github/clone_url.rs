//! Clone from GitHub: line parser, anonymous public check, and the error
//! line copy (clone doc L65-66, L171). No token is read or sent here.

use super::*;
use serde_json::Value;

/// One problem with one numbered line in the Clone box.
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

/// Anonymous `GET` with no Authorization header. Production is the Linux
/// host soup lookup (Pull refresh). Tests use a fake.
pub trait AnonymousLookup {
    fn get_anonymous(&self, url: &str) -> Result<AnonResponse, GitHubError>;

    /// Fetches a public API response without following HTTP redirects.
    fn get_anonymous_no_redirect(&self, url: &str) -> Result<AnonResponse, GitHubError>;
}

/// Outcome of the public check for one line.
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

/// Optional evidence for advisory history review. Linked source updates use
/// the checked lookup below and must refuse unavailable evidence.
pub fn github_branch_ref_tip(
    lookup: &(impl AnonymousLookup + ?Sized),
    repo: &GithubRepoRef,
    source_ref: &str,
) -> Option<git2::Oid> {
    github_branch_ref_tip_checked(lookup, repo, source_ref).ok()
}

/// Safe diagnostics; never include an HTTP response body or transport details.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceTipError {
    RateLimited,
    Unreachable,
    HttpStatus(u16),
    InvalidSource,
    InvalidResponse,
}

impl std::fmt::Display for SourceTipError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::RateLimited => f.write_str(
                "GitHub's anonymous API rate limit has been reached. Wait for the limit to reset, \
                 then choose Update from source again. This quota is shared by your network; \
                 signing in does not change this anonymous check.",
            ),
            Self::Unreachable => f.write_str(
                "Could not reach GitHub to verify the source branch. Check your connection and try again.",
            ),
            Self::HttpStatus(status) => write!(
                f,
                "GitHub source verification returned HTTP {status}. Check GitHub's availability \
                 and that the saved source branch is still public, then try again."
            ),
            Self::InvalidSource => f.write_str(
                "The saved GitHub source or branch is invalid. Review the repository's source configuration.",
            ),
            Self::InvalidResponse => f.write_str(
                "GitHub did not return a valid commit for the exact source branch. \
                 Check the source branch and try again.",
            ),
        }
    }
}

/// Read the exact branch commit anonymously, without redirects or fallback.
pub fn github_branch_ref_tip_checked(
    lookup: &(impl AnonymousLookup + ?Sized),
    repo: &GithubRepoRef,
    source_ref: &str,
) -> Result<git2::Oid, SourceTipError> {
    let url =
        github_branch_ref_api_url(repo, source_ref).map_err(|_| SourceTipError::InvalidSource)?;
    let response = lookup
        .get_anonymous_no_redirect(&url)
        .map_err(|_| SourceTipError::Unreachable)?;
    if response.status == 429
        || (response.status == 403 && response.rate_limit_remaining == Some(0))
    {
        return Err(SourceTipError::RateLimited);
    }
    if response.status != 200 {
        return Err(SourceTipError::HttpStatus(response.status));
    }
    let value: Value =
        serde_json::from_str(&response.body).map_err(|_| SourceTipError::InvalidResponse)?;
    if value.get("ref").and_then(Value::as_str) != Some(source_ref) {
        return Err(SourceTipError::InvalidResponse);
    }
    let object = value.get("object").ok_or(SourceTipError::InvalidResponse)?;
    if object.get("type").and_then(Value::as_str) != Some("commit") {
        return Err(SourceTipError::InvalidResponse);
    }
    let sha = object
        .get("sha")
        .and_then(Value::as_str)
        .ok_or(SourceTipError::InvalidResponse)?;
    git2::Oid::from_str(sha).map_err(|_| SourceTipError::InvalidResponse)
}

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
pub fn clone_refused_as_not_public(message: &str) -> bool {
    message.contains(crate::git::ANON_CLONE_REFUSED)
}

/// The dialog error line (doc L171). One problem kind at a time: URL
/// errors are shown before any network check runs.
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
