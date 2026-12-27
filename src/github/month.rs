//! One month of commit days on the default branch.
//!
//! Anonymous `GET` only. The caller keeps the result in the open calendar.
//! This module does not write a worktree cache.

use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;

use super::{github_repo_about_api_url, AnonResponse, AnonymousLookup, GitHubError, GithubRepoRef};

/// Commits asked for on one page. A shorter page is the end of the month.
pub const MONTH_PAGE_LEN: usize = 100;

/// Stop a month that never returns a short page.
pub const MONTH_MAX_PAGES: u32 = 50;

/// Why a month page did not load. The calendar shows this. It is not a clone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonthMiss {
    RateLimited,
    NotPublic,
    Unreachable,
}

/// One page of commit timestamps, newest first as GitHub returns them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonthPage {
    pub dates: Vec<String>,
    /// JSON array length. A commit with no timestamp still counts.
    pub len: usize,
    /// No later page exists.
    pub done: bool,
}

/// What the calendar does after one page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonthStep {
    /// The next page may still name a day that this page did not.
    Another,
    /// Every day in the month is known.
    Finished,
    /// The page cap was hit before the month ended.
    TooLong,
}

/// `Finished` when the page is short or every day in the month already has a
/// commit. `TooLong` when a full page still leaves a day unknown at the cap.
#[must_use]
pub fn month_after_page(
    page_len: usize,
    pages_fetched: u32,
    days_known: u8,
    span: u8,
) -> MonthStep {
    if page_len < MONTH_PAGE_LEN || (span > 0 && days_known >= span) {
        MonthStep::Finished
    } else if pages_fetched >= MONTH_MAX_PAGES {
        MonthStep::TooLong
    } else {
        MonthStep::Another
    }
}

/// `GET /repos/{owner}/{name}/commits` for one page of the default branch.
pub fn month_commits_url(
    repo: &GithubRepoRef,
    branch: &str,
    since: &str,
    until: &str,
    page: u32,
) -> Result<String, GitHubError> {
    let base = github_repo_about_api_url(repo)?;
    if !branch_ok(branch) || since.is_empty() || until.is_empty() {
        return Err(GitHubError::InvalidBrowserUri(branch.to_string()));
    }
    let page = page.max(1);
    Ok(format!(
        "{base}/commits?sha={}&since={}&until={}&per_page={MONTH_PAGE_LEN}&page={page}",
        encode_query(branch),
        encode_query(since),
        encode_query(until),
    ))
}

/// Default branch from `GET /repos/{owner}/{name}`. A private repository is
/// [`MonthMiss::NotPublic`]. A body with no branch is [`MonthMiss::Unreachable`].
pub fn read_default_branch(body: &str) -> Result<String, MonthMiss> {
    let value: Value = serde_json::from_str(body).map_err(|_| MonthMiss::Unreachable)?;
    if value.get("private").and_then(Value::as_bool) != Some(false) {
        return Err(MonthMiss::NotPublic);
    }
    let branch = value
        .get("default_branch")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if branch_ok(branch) {
        Ok(branch.to_string())
    } else {
        Err(MonthMiss::Unreachable)
    }
}

fn read_commit_page(body: &str) -> Option<MonthPage> {
    let value: Value = serde_json::from_str(body).ok()?;
    let array = value.as_array()?;
    Some(MonthPage {
        dates: array.iter().filter_map(commit_stamp).collect(),
        len: array.len(),
        done: array.len() < MONTH_PAGE_LEN,
    })
}

/// The default branch. `cancel` stops before the request leaves.
pub fn load_default_branch(
    lookup: &(impl AnonymousLookup + ?Sized),
    repo: &GithubRepoRef,
    cancel: &AtomicBool,
) -> Result<String, MonthMiss> {
    if cancel.load(Ordering::Acquire) {
        return Err(MonthMiss::Unreachable);
    }
    let url = github_repo_about_api_url(repo).map_err(|_| MonthMiss::Unreachable)?;
    let response = lookup
        .get_anonymous(&url)
        .map_err(|_| MonthMiss::Unreachable)?;
    if cancel.load(Ordering::Acquire) {
        return Err(MonthMiss::Unreachable);
    }
    classify(&response)?;
    read_default_branch(&response.body)
}

/// One commits page. An empty repository (`409`) is a finished page with no days.
pub fn load_commit_page(
    lookup: &(impl AnonymousLookup + ?Sized),
    repo: &GithubRepoRef,
    branch: &str,
    since: &str,
    until: &str,
    page: u32,
    cancel: &AtomicBool,
) -> Result<MonthPage, MonthMiss> {
    if cancel.load(Ordering::Acquire) {
        return Err(MonthMiss::Unreachable);
    }
    let url =
        month_commits_url(repo, branch, since, until, page).map_err(|_| MonthMiss::Unreachable)?;
    let response = lookup
        .get_anonymous(&url)
        .map_err(|_| MonthMiss::Unreachable)?;
    if cancel.load(Ordering::Acquire) {
        return Err(MonthMiss::Unreachable);
    }
    if response.status == 409 {
        return Ok(MonthPage {
            dates: Vec::new(),
            len: 0,
            done: true,
        });
    }
    classify(&response)?;
    read_commit_page(&response.body).ok_or(MonthMiss::Unreachable)
}

/// A commit already returned by a month page. The newest one for a day is
/// enough to lock that date, so the calendar does not ask for the day again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonthHit {
    pub sha: String,
    pub subject: String,
    pub at: String,
}

/// One month page, including the commit id and subject.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonthHits {
    pub commits: Vec<MonthHit>,
    pub len: usize,
    pub done: bool,
}

/// The same commits request as [`load_commit_page`], keeping the id and subject.
pub fn load_month_hits(
    lookup: &(impl AnonymousLookup + ?Sized),
    repo: &GithubRepoRef,
    branch: &str,
    since: &str,
    until: &str,
    page: u32,
    cancel: &AtomicBool,
) -> Result<MonthHits, MonthMiss> {
    if cancel.load(Ordering::Acquire) {
        return Err(MonthMiss::Unreachable);
    }
    let url =
        month_commits_url(repo, branch, since, until, page).map_err(|_| MonthMiss::Unreachable)?;
    let response = lookup
        .get_anonymous(&url)
        .map_err(|_| MonthMiss::Unreachable)?;
    if cancel.load(Ordering::Acquire) {
        return Err(MonthMiss::Unreachable);
    }
    if response.status == 409 {
        return Ok(MonthHits {
            commits: Vec::new(),
            len: 0,
            done: true,
        });
    }
    classify(&response)?;
    read_month_hits(&response.body).ok_or(MonthMiss::Unreachable)
}

fn read_month_hits(body: &str) -> Option<MonthHits> {
    let value: Value = serde_json::from_str(body).ok()?;
    let array = value.as_array()?;
    Some(MonthHits {
        commits: array.iter().filter_map(read_month_hit).collect(),
        len: array.len(),
        done: array.len() < MONTH_PAGE_LEN,
    })
}

fn read_month_hit(item: &Value) -> Option<MonthHit> {
    let sha = item.get("sha")?.as_str()?.trim();
    if sha.len() != 40 || !sha.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let commit = item.get("commit")?;
    let message = commit.get("message")?.as_str()?;
    let subject = message.lines().next().unwrap_or("").trim();
    if subject.is_empty() {
        return None;
    }
    let at = commit_stamp(item)?;
    Some(MonthHit {
        sha: sha.to_ascii_lowercase(),
        subject: subject.to_string(),
        at,
    })
}

fn classify(response: &AnonResponse) -> Result<(), MonthMiss> {
    match response.status {
        403 | 429 if response.rate_limit_remaining == Some(0) => Err(MonthMiss::RateLimited),
        200 => Ok(()),
        401 | 403 | 404 => Err(MonthMiss::NotPublic),
        _ => Err(MonthMiss::Unreachable),
    }
}

fn commit_stamp(item: &Value) -> Option<String> {
    let commit = item.get("commit")?;
    let date = commit
        .get("committer")
        .and_then(|who| who.get("date"))
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .or_else(|| {
            commit
                .get("author")
                .and_then(|who| who.get("date"))
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
        })?;
    Some(date.to_string())
}

fn branch_ok(branch: &str) -> bool {
    !branch.is_empty()
        && git2::Reference::is_valid_name(&format!("refs/heads/{branch}"))
        && !branch.bytes().any(|byte| byte.is_ascii_whitespace())
}

fn encode_query(text: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push('%');
            out.push(char::from(HEX[usize::from(byte >> 4)]));
            out.push(char::from(HEX[usize::from(byte & 0x0f)]));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    struct Seq {
        urls: Mutex<Vec<String>>,
        answers: Mutex<VecDeque<Result<AnonResponse, GitHubError>>>,
    }

    impl Seq {
        fn new(answers: Vec<Result<AnonResponse, GitHubError>>) -> Self {
            Self {
                urls: Mutex::new(Vec::new()),
                answers: Mutex::new(answers.into()),
            }
        }
    }

    impl AnonymousLookup for Seq {
        fn get_anonymous(&self, url: &str) -> Result<AnonResponse, GitHubError> {
            self.urls.lock().expect("urls").push(url.to_string());
            self.answers
                .lock()
                .expect("answers")
                .pop_front()
                .unwrap_or(Err(GitHubError::Transport("empty".into())))
        }

        fn get_anonymous_no_redirect(&self, url: &str) -> Result<AnonResponse, GitHubError> {
            self.get_anonymous(url)
        }
    }

    fn repo() -> GithubRepoRef {
        GithubRepoRef {
            owner: "acme".into(),
            name: "app".into(),
        }
    }

    fn ok(status: u16, remaining: Option<u64>, body: &str) -> Result<AnonResponse, GitHubError> {
        Ok(AnonResponse {
            status,
            rate_limit_remaining: remaining,
            body: body.to_string(),
        })
    }

    #[test]
    fn month_source_does_not_touch_the_unpacked_cache() {
        let src = include_str!("month.rs");
        let banned = format!(".{}-mgr/{}", "git", "github");
        assert!(!src.contains(&banned));
    }

    #[test]
    fn commits_url_names_one_page_of_the_branch() {
        let url = month_commits_url(
            &repo(),
            "release/1.0",
            "2026-12-01T00:00:00Z",
            "2027-01-01T00:00:00+00:00",
            2,
        )
        .expect("url");
        assert_eq!(
            url,
            "https://api.github.com/repos/acme/app/commits?sha=release%2F1.0&since=2026-12-01T00%3A00%3A00Z&until=2027-01-01T00%3A00%3A00%2B00%3A00&per_page=100&page=2"
        );
        assert!(month_commits_url(&repo(), "has space", "a", "b", 1).is_err());
    }

    #[test]
    fn default_branch_rejects_a_private_repo_and_a_missing_name() {
        assert_eq!(
            read_default_branch(r#"{"private":false,"default_branch":"trunk"}"#).as_deref(),
            Ok("trunk")
        );
        assert_eq!(
            read_default_branch(r#"{"private":true,"default_branch":"main"}"#),
            Err(MonthMiss::NotPublic)
        );
        assert_eq!(
            read_default_branch(r#"{"private":false}"#),
            Err(MonthMiss::Unreachable)
        );
    }

    #[test]
    fn commit_dates_prefer_the_committer() {
        let body = r#"[{"commit":{"committer":{"date":"2026-12-03T12:00:00Z"},"author":{"date":"2026-12-01T12:00:00Z"}}},{"commit":{"author":{"date":"2026-12-04T12:00:00Z"}}},{"commit":{}}]"#;
        assert_eq!(
            read_commit_page(body).expect("dates").dates,
            vec![
                "2026-12-03T12:00:00Z".to_string(),
                "2026-12-04T12:00:00Z".to_string(),
            ]
        );
        assert!(read_commit_page("{\"message\":\"nope\"}").is_none());
    }

    #[test]
    fn a_full_page_continues_until_every_day_or_the_cap() {
        assert_eq!(month_after_page(100, 1, 2, 31), MonthStep::Another);
        assert_eq!(month_after_page(3, 1, 1, 31), MonthStep::Finished);
        assert_eq!(month_after_page(100, 4, 31, 31), MonthStep::Finished);
        assert_eq!(
            month_after_page(100, MONTH_MAX_PAGES, 10, 31),
            MonthStep::TooLong
        );
        assert_eq!(month_after_page(0, 1, 0, 31), MonthStep::Finished);
    }

    #[test]
    fn load_reads_the_branch_then_one_page_and_stops_when_cancelled() {
        let cancel = AtomicBool::new(false);
        let lookup = Seq::new(vec![ok(
            200,
            Some(40),
            r#"{"private":false,"default_branch":"main"}"#,
        )]);
        assert_eq!(
            load_default_branch(&lookup, &repo(), &cancel).as_deref(),
            Ok("main")
        );
        let lookup = Seq::new(vec![ok(
            200,
            Some(40),
            r#"[{"commit":{"committer":{"date":"2026-12-02T00:00:00Z"}}}]"#,
        )]);
        let page = load_commit_page(
            &lookup,
            &repo(),
            "main",
            "2026-12-01T00:00:00Z",
            "2027-01-01T00:00:00Z",
            1,
            &cancel,
        )
        .expect("page");
        assert!(page.done);
        assert_eq!(page.len, 1);
        assert_eq!(page.dates, vec!["2026-12-02T00:00:00Z".to_string()]);
        assert!(lookup.urls.lock().expect("urls")[0].contains("sha=main"));

        let lookup = Seq::new(vec![ok(409, Some(40), "")]);
        let empty = load_commit_page(
            &lookup,
            &repo(),
            "main",
            "2026-12-01T00:00:00Z",
            "2027-01-01T00:00:00Z",
            1,
            &cancel,
        )
        .expect("empty repo");
        assert!(empty.done && empty.dates.is_empty() && empty.len == 0);

        let lookup = Seq::new(vec![ok(403, Some(0), "{}")]);
        assert_eq!(
            load_default_branch(&lookup, &repo(), &cancel),
            Err(MonthMiss::RateLimited)
        );
        let lookup = Seq::new(vec![ok(404, Some(10), "{}")]);
        assert_eq!(
            load_commit_page(&lookup, &repo(), "main", "since", "until", 1, &cancel,),
            Err(MonthMiss::NotPublic)
        );
        let lookup = Seq::new(vec![Err(GitHubError::Transport("offline".into()))]);
        assert_eq!(
            load_default_branch(&lookup, &repo(), &cancel),
            Err(MonthMiss::Unreachable)
        );
        cancel.store(true, Ordering::Release);
        let lookup = Seq::new(vec![ok(200, Some(1), "{}")]);
        assert_eq!(
            load_default_branch(&lookup, &repo(), &cancel),
            Err(MonthMiss::Unreachable)
        );
        assert!(lookup.urls.lock().expect("urls").is_empty());
    }
}
