use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::github::{AnonResponse, GitHubError};

/// Answers every anonymous GET with one fixed result and counts calls.
struct Fake(Result<(u16, String), String>, Cell<usize>);

impl Fake {
    fn about(text: &str, stars: u64) -> Self {
        let body = serde_json::json!({ "description": text, "stargazers_count": stars });
        Self(Ok((200, body.to_string())), Cell::new(0))
    }

    fn timed_out() -> Self {
        Self(Err("timed out".into()), Cell::new(0))
    }
}

impl AnonymousLookup for Fake {
    fn get_anonymous(&self, _url: &str) -> Result<AnonResponse, GitHubError> {
        self.1.set(self.1.get() + 1);
        match &self.0 {
            Ok((status, body)) => Ok(AnonResponse {
                status: *status,
                rate_limit_remaining: Some(10),
                body: body.clone(),
            }),
            Err(text) => Err(GitHubError::Transport(text.clone())),
        }
    }
}

fn git(dir: &Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .status()
        .expect("git");
    assert!(status.success(), "git {args:?}");
}

fn identity(dir: &Path) {
    git(dir, &["config", "user.name", "Tester"]);
    git(dir, &["config", "user.email", "tester@example.test"]);
}

fn acme() -> GithubRepoRef {
    GithubRepoRef {
        owner: "acme".into(),
        name: "app".into(),
    }
}

/// A bare source, an upstream writer, and a clone of it. `linked` adds a
/// committed clone.json for acme/app (About "Old", 1 star) to the clone.
fn setup(root: &Path, linked: bool) -> (PathBuf, PathBuf) {
    let source = root.join("source.git");
    git(root, &["init", "-q", "--bare", "-b", "main", "source.git"]);
    let writer = root.join("writer");
    fs::create_dir_all(&writer).expect("dir");
    git(&writer, &["init", "-q", "-b", "main"]);
    identity(&writer);
    fs::write(writer.join("README.md"), "one\n").expect("readme");
    git(&writer, &["add", "-A"]);
    git(&writer, &["commit", "-q", "-m", "one"]);
    let url = format!("file://{}", source.display());
    git(&writer, &["remote", "add", "origin", &url]);
    git(&writer, &["push", "-q", "-u", "origin", "main"]);
    let clone = root.join("clone");
    git(root, &["clone", "-q", &url, "clone"]);
    identity(&clone);
    if linked {
        let record = CloneRecord {
            source: acme(),
            about: Some("Old".into()),
            stars: Some(1),
        };
        write_clone_json(&clone, &record).expect("clone.json");
        git(&clone, &["add", "-A"]);
        git(&clone, &["commit", "-q", "-m", "record"]);
    }
    (writer, clone)
}

fn upstream_moves(writer: &Path) {
    fs::write(writer.join("NEW.md"), "two\n").expect("new");
    git(writer, &["add", "-A"]);
    git(writer, &["commit", "-q", "-m", "two"]);
    git(writer, &["push", "-q", "origin", "main"]);
}

fn log_lines(clone: &Path) -> Vec<String> {
    fs::read_to_string(clone.join(".git").join(PULL_UPDATE_LOG_REL))
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

fn head_record(clone: &Path) -> CloneRecord {
    committed_record(clone).expect("record in HEAD")
}

fn head_id(clone: &Path) -> git2::Oid {
    head_oid(clone).expect("head")
}

#[test]
fn linked_fetch_pull_refreshes_and_logs() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (writer, clone) = setup(tmp.path(), true);
    upstream_moves(&writer);
    let lookup = Fake::about("New", 2);
    let pulled = fetch_and_pull_and_refresh(&clone, "origin", None, &lookup).expect("pull");
    assert_eq!(
        pulled,
        PullResult::FastForward,
        "the source commit becomes the branch history"
    );
    let repo = git2::Repository::open(&clone).expect("repo");
    let head = repo.head().expect("head").peel_to_commit().expect("commit");
    assert_eq!(head.parent_count(), 1, "the pull tip is not a merge");
    let source = head.parent(0).expect("source commit");
    assert_eq!(
        source.summary(),
        Some("two"),
        "source commit keeps its message"
    );
    assert_eq!(source.parent_count(), 1, "the source commit is not a merge");
    assert!(
        clone.join("NEW.md").exists(),
        "the fetched commit is in the worktree"
    );
    assert_eq!(
        head_record(&clone).about.as_deref(),
        Some("New"),
        "clone.json refreshed in HEAD"
    );
    let lines = log_lines(&clone);
    assert_eq!(lines.len(), 1, "one pull-update record");
    assert!(lines[0].contains("pull update ran from github.com/acme/app: clone data committed"));
    assert!(!lines[0].contains("star"), "no stars in the record");
}

#[test]
fn plain_repo_fetch_pull_is_untouched() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (writer, clone) = setup(tmp.path(), false);
    upstream_moves(&writer);
    let lookup = Fake::about("New", 2);
    let pulled = fetch_and_pull_and_refresh(&clone, "origin", None, &lookup).expect("pull");
    assert_eq!(pulled, PullResult::FastForward);
    assert_eq!(
        lookup.1.get(),
        0,
        "no GitHub call for a repo that is not a linked clone"
    );
    assert!(log_lines(&clone).is_empty(), "no pull-update record");
}

#[test]
fn timeout_counts_as_skipped() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (writer, clone) = setup(tmp.path(), true);
    upstream_moves(&writer);
    let pulled =
        fetch_and_pull_and_refresh(&clone, "origin", None, &Fake::timed_out()).expect("pull");
    assert_eq!(
        pulled,
        PullResult::FastForward,
        "a lookup timeout never blocks Pull"
    );
    let repo = git2::Repository::open(&clone).expect("repo");
    let head = repo.head().expect("head").peel_to_commit().expect("commit");
    assert_eq!(
        head.parent_count(),
        1,
        "the preserved record is not a merge"
    );
    assert_eq!(
        head.parent(0).expect("source").summary(),
        Some("two"),
        "the source commit stays under the clone record"
    );
    assert_eq!(
        head_record(&clone).about.as_deref(),
        Some("Old"),
        "nothing refreshed"
    );
    let lines = log_lines(&clone);
    assert_eq!(lines.len(), 1);
    assert!(
        lines[0].ends_with("clone data not refreshed"),
        "Skipped: {}",
        lines[0]
    );
}

#[test]
fn unchanged_pull_logs_without_commit() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (_writer, clone) = setup(tmp.path(), true);
    let before = head_id(&clone);
    let pulled =
        fetch_and_pull_and_refresh(&clone, "origin", None, &Fake::about("Old", 1)).expect("pull");
    assert_eq!(
        pulled,
        PullResult::FastForward,
        "nothing new reads as a fast-forward"
    );
    assert_eq!(head_id(&clone), before, "no clone-data commit");
    let lines = log_lines(&clone);
    assert_eq!(
        lines.len(),
        1,
        "Git Manager only records that a pull update ran"
    );
    assert!(
        lines[0].ends_with("clone data unchanged, no commit"),
        "{}",
        lines[0]
    );
}

#[test]
fn continue_route_refreshes_after_the_resolution() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (_writer, clone) = setup(tmp.path(), true);
    let before = head_id(&clone);
    let pulled =
        fetch_and_continue_pull_and_refresh(&clone, "origin", None, &Fake::about("Newer", 1))
            .expect("continue");
    assert_eq!(pulled, ContinuePull::Current);
    assert_ne!(
        head_id(&clone),
        before,
        "one silent automatic commit on top"
    );
    assert_eq!(head_record(&clone).about.as_deref(), Some("Newer"));
    assert!(log_lines(&clone)[0].contains("clone data committed as"));
}

#[test]
fn pull_update_log_keeps_the_last_200_lines() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (_writer, clone) = setup(tmp.path(), true);
    let path = clone.join(".git").join(PULL_UPDATE_LOG_REL);
    fs::create_dir_all(path.parent().expect("dir")).expect("dir");
    let old: String = (0..250).map(|n| format!("old {n}\n")).collect();
    fs::write(&path, old).expect("seed");
    fetch_and_pull_and_refresh(&clone, "origin", None, &Fake::about("Old", 1)).expect("pull");
    let lines = log_lines(&clone);
    assert_eq!(lines.len(), 200, "the log is capped");
    assert_eq!(lines[0], "old 51", "oldest lines go first");
    assert!(
        lines[199].contains("pull update ran"),
        "the new record is last"
    );
}

#[test]
fn pull_update_line_names_source_and_outcome() {
    assert_eq!(
        pull_update_line("2026-10-14T06:00:00-07", &acme(), &RefreshOutcome::Unchanged),
        "2026-10-14T06:00:00-07 pull update ran from github.com/acme/app: clone data unchanged, no commit"
    );
}

#[test]
fn pull_buttons_route_through_the_refresh() {
    let watch = include_str!("../app/window/repo_watch.rs");
    let picker = include_str!("../app/window/library_picker.rs");
    assert!(
        watch.contains("clone_refresh::fetch_and_pull_and_refresh("),
        "Refresh/Pull"
    );
    assert!(
        watch.contains("clone_refresh::fetch_and_continue_pull_and_refresh("),
        "continue Pull"
    );
    assert!(
        picker.contains("clone_refresh::fetch_and_pull_and_refresh("),
        "catalog Pull"
    );
    for (name, text) in [("repo_watch", watch), ("library_picker", picker)] {
        assert!(
            !text.contains("git::fetch_and_pull_upstream(&path"),
            "{name}: no direct fetch+pull"
        );
        assert!(
            !text.contains("git::fetch_and_continue_pull(&path"),
            "{name}: no direct continue"
        );
    }
    assert!(
        watch.contains("github::AnonymousSoup3Lookup"),
        "the real lookup"
    );
}

#[test]
fn refresh_and_lookup_modules_are_compiled_in() {
    let worktree = include_str!("mod.rs");
    let github = include_str!("../github/mod.rs");
    assert!(
        worktree.contains("\npub(crate) mod clone_record;\npub(crate) mod clone_refresh;\n"),
        "no gate"
    );
    assert!(
        !worktree.contains("when Pull runs on a linked clone"),
        "stale comment gone"
    );
    assert!(
        github.contains("mod clone;\nmod clone_url;\n"),
        "clone_url has no module gate"
    );
    assert!(
        github.contains("pub use clone::*;\npub use clone_url::*;\n"),
        "clone_url is re-exported"
    );
}
