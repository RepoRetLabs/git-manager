//! One day of commits on the default branch.
//!
//! Anonymous `GET` only. The caller keeps the rows in the open calendar.
//! This module does not write a worktree cache.

use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;

use super::{month_commits_url, AnonResponse, AnonymousLookup, GithubRepoRef, MonthMiss};

/// One commit from a day page. `subject` is the first line of `message`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayCommit {
    pub sha: String,
    pub subject: String,
    pub message: String,
    pub at: String,
}

/// One commits page for a day, newest first as GitHub returns them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayPage {
    pub commits: Vec<DayCommit>,
    /// JSON array length. A commit with no id still counts.
    pub len: usize,
    /// No later page exists.
    pub done: bool,
}

/// `GET /repos/{owner}/{name}/commits` for one page of one day.
pub fn day_commits_url(
    repo: &GithubRepoRef,
    branch: &str,
    since: &str,
    until: &str,
    page: u32,
) -> Result<String, super::GitHubError> {
    month_commits_url(repo, branch, since, until, page)
}

/// The first seven characters of a 40-digit commit id.
#[must_use]
pub fn short_commit_id(sha: &str) -> Option<&str> {
    sha_ok(sha).then(|| &sha[..7])
}

/// Parse one commits page. A commit without an id or a message is skipped.
#[must_use]
pub fn read_day_page(body: &str) -> Option<DayPage> {
    let value: Value = serde_json::from_str(body).ok()?;
    let array = value.as_array()?;
    Some(DayPage {
        commits: array.iter().filter_map(read_day_commit).collect(),
        len: array.len(),
        done: array.len() < super::MONTH_PAGE_LEN,
    })
}

/// One commits page. An empty repository (`409`) is a finished page with no rows.
pub fn load_day_page(
    lookup: &(impl AnonymousLookup + ?Sized),
    repo: &GithubRepoRef,
    branch: &str,
    since: &str,
    until: &str,
    page: u32,
    cancel: &AtomicBool,
) -> Result<DayPage, MonthMiss> {
    if cancel.load(Ordering::Acquire) {
        return Err(MonthMiss::Unreachable);
    }
    let url =
        day_commits_url(repo, branch, since, until, page).map_err(|_| MonthMiss::Unreachable)?;
    let response = lookup
        .get_anonymous(&url)
        .map_err(|_| MonthMiss::Unreachable)?;
    if cancel.load(Ordering::Acquire) {
        return Err(MonthMiss::Unreachable);
    }
    if response.status == 409 {
        return Ok(DayPage {
            commits: Vec::new(),
            len: 0,
            done: true,
        });
    }
    classify(&response)?;
    read_day_page(&response.body).ok_or(MonthMiss::Unreachable)
}

fn read_day_commit(item: &Value) -> Option<DayCommit> {
    let sha = item.get("sha")?.as_str()?.trim();
    if !sha_ok(sha) {
        return None;
    }
    let commit = item.get("commit")?;
    let message = commit.get("message")?.as_str()?;
    if message.is_empty() {
        return None;
    }
    let subject = message.lines().next().unwrap_or("").trim();
    if subject.is_empty() {
        return None;
    }
    let at = commit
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
    Some(DayCommit {
        sha: sha.to_ascii_lowercase(),
        subject: subject.to_string(),
        message: message.to_string(),
        at: at.to_string(),
    })
}

fn sha_ok(sha: &str) -> bool {
    sha.len() == 40 && sha.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn classify(response: &AnonResponse) -> Result<(), MonthMiss> {
    match response.status {
        403 | 429 if response.rate_limit_remaining == Some(0) => Err(MonthMiss::RateLimited),
        200 => Ok(()),
        401 | 403 | 404 => Err(MonthMiss::NotPublic),
        _ => Err(MonthMiss::Unreachable),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    struct Once {
        status: u16,
        remaining: Option<u64>,
        body: String,
        calls: std::sync::Mutex<Vec<String>>,
    }

    impl AnonymousLookup for Once {
        fn get_anonymous(&self, url: &str) -> Result<AnonResponse, super::super::GitHubError> {
            self.calls.lock().expect("calls").push(url.to_string());
            Ok(AnonResponse {
                status: self.status,
                rate_limit_remaining: self.remaining,
                body: self.body.clone(),
            })
        }

        fn get_anonymous_no_redirect(
            &self,
            url: &str,
        ) -> Result<AnonResponse, super::super::GitHubError> {
            self.get_anonymous(url)
        }
    }

    fn repo() -> GithubRepoRef {
        GithubRepoRef {
            owner: "acme".into(),
            name: "app".into(),
        }
    }

    #[test]
    fn day_source_does_not_touch_the_unpacked_cache() {
        let src = include_str!("day.rs");
        let banned = format!(".{}-mgr/{}", "git", "github");
        assert!(!src.contains(&banned));
    }

    #[test]
    fn day_page_keeps_the_subject_the_message_and_the_short_id() {
        let sha = "abcdef1234567890abcdef1234567890abcdef12";
        let body = format!(
            r#"[{{"sha":"{sha}","commit":{{"message":"Freeze the grid\n\nKeep the bytes.","committer":{{"date":"2026-12-03T12:00:00Z"}}}}}},{{"sha":"nope","commit":{{"message":"skip"}}}}]"#
        );
        let page = read_day_page(&body).expect("page");
        assert_eq!(page.len, 2);
        assert!(page.done);
        assert_eq!(page.commits.len(), 1);
        assert_eq!(page.commits[0].subject, "Freeze the grid");
        assert_eq!(
            page.commits[0].message,
            "Freeze the grid\n\nKeep the bytes."
        );
        assert_eq!(short_commit_id(&page.commits[0].sha), Some("abcdef1"));
        assert!(read_day_page(r#"{"message":"nope"}"#).is_none());
    }

    #[test]
    fn day_url_matches_the_commits_query() {
        let url = day_commits_url(
            &repo(),
            "main",
            "2026-12-03T00:00:00Z",
            "2026-12-04T00:00:00Z",
            1,
        )
        .expect("url");
        assert_eq!(
            url,
            month_commits_url(
                &repo(),
                "main",
                "2026-12-03T00:00:00Z",
                "2026-12-04T00:00:00Z",
                1
            )
            .expect("month")
        );
    }

    #[test]
    fn empty_repository_is_a_finished_day() {
        let lookup = Once {
            status: 409,
            remaining: Some(10),
            body: String::new(),
            calls: std::sync::Mutex::new(Vec::new()),
        };
        let page = load_day_page(
            &lookup,
            &repo(),
            "main",
            "2026-12-03T00:00:00Z",
            "2026-12-04T00:00:00Z",
            1,
            &AtomicBool::new(false),
        )
        .expect("empty");
        assert!(page.commits.is_empty());
        assert!(page.done);
        assert_eq!(page.len, 0);
    }

    #[test]
    fn a_cancelled_day_does_not_send() {
        let lookup = Once {
            status: 200,
            remaining: Some(10),
            body: "[]".into(),
            calls: std::sync::Mutex::new(Vec::new()),
        };
        let err = load_day_page(
            &lookup,
            &repo(),
            "main",
            "a",
            "b",
            1,
            &AtomicBool::new(true),
        )
        .expect_err("cancel");
        assert_eq!(err, MonthMiss::Unreachable);
        assert!(lookup.calls.lock().expect("calls").is_empty());
    }
}
