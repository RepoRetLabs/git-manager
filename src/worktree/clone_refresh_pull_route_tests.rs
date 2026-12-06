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

    fn get_anonymous_no_redirect(&self, url: &str) -> Result<AnonResponse, GitHubError> {
        self.get_anonymous(url)
    }
}

struct FakeBranchRef {
    tip: git2::Oid,
    calls: Cell<usize>,
}

struct RateLimitedRef {
    status: u16,
    remaining: Option<u64>,
}

impl AnonymousLookup for RateLimitedRef {
    fn get_anonymous(&self, _url: &str) -> Result<AnonResponse, GitHubError> {
        Ok(AnonResponse {
            status: self.status,
            rate_limit_remaining: self.remaining,
            body: "{}".into(),
        })
    }

    fn get_anonymous_no_redirect(&self, url: &str) -> Result<AnonResponse, GitHubError> {
        self.get_anonymous(url)
    }
}

impl AnonymousLookup for FakeBranchRef {
    fn get_anonymous(&self, url: &str) -> Result<AnonResponse, GitHubError> {
        let body = if url.ends_with("/git/ref/heads/main") {
            self.calls.set(self.calls.get() + 1);
            serde_json::json!({
                "ref": "refs/heads/main",
                "object": { "type": "commit", "sha": self.tip.to_string() }
            })
        } else {
            serde_json::json!({ "description": "New", "stargazers_count": 2 })
        };
        Ok(AnonResponse {
            status: 200,
            rate_limit_remaining: Some(10),
            body: body.to_string(),
        })
    }

    fn get_anonymous_no_redirect(&self, url: &str) -> Result<AnonResponse, GitHubError> {
        self.get_anonymous(url)
    }
}

struct ChangingBranchRef {
    answer: FakeBranchRef,
    clone: PathBuf,
    replacement: git2::Oid,
}

impl AnonymousLookup for ChangingBranchRef {
    fn get_anonymous(&self, url: &str) -> Result<AnonResponse, GitHubError> {
        self.answer.get_anonymous(url)
    }

    fn get_anonymous_no_redirect(&self, url: &str) -> Result<AnonResponse, GitHubError> {
        let repo = git2::Repository::open(&self.clone).expect("repo");
        repo.reference(
            "refs/remotes/origin/main",
            self.replacement,
            true,
            "test tracking change",
        )
        .expect("change tracking ref");
        self.answer.get_anonymous_no_redirect(url)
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

/// A bare source, an upstream writer, and a clone with optional local link state.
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
        crate::worktree::clone_record::record_clone(&clone, &record).expect("clone state");
    }
    (writer, clone)
}

fn upstream_moves(writer: &Path) {
    fs::write(writer.join("NEW.md"), "two\n").expect("new");
    git(writer, &["add", "-A"]);
    git(writer, &["commit", "-q", "-m", "two"]);
    git(writer, &["push", "-q", "origin", "main"]);
}

fn verified_source(clone: &Path, source: &Path) {
    let repo = git2::Repository::open(clone).unwrap();
    repo.remote_set_url("origin", "https://github.com/acme/app.git")
        .unwrap();
    repo.config()
        .unwrap()
        .set_str(
            &format!("url.file://{}.insteadOf", source.display()),
            "https://github.com/acme/app.git",
        )
        .unwrap();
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

fn branch_tip(dir: &Path) -> git2::Oid {
    git2::Repository::open(dir)
        .expect("repo")
        .head()
        .expect("head")
        .peel_to_commit()
        .expect("commit")
        .id()
}

#[test]
fn linked_unconfirmed_pull_refuses_file_deletion() {
    let tmp = tempfile::tempdir().unwrap();
    let (writer, clone) = setup(tmp.path(), true);
    git(&writer, &["rm", "-q", "README.md"]);
    upstream_moves(&writer);
    crate::git::fetch_remote(&clone, "origin", None).unwrap();
    let before = head_id(&clone);
    assert!(
        pull_and_refresh(&clone, &Fake::about("Old", 1)).is_err(),
        "linked unconfirmed Pull must refuse checkout"
    );
    assert_eq!(head_id(&clone), before);
    assert_eq!(fs::read(clone.join("README.md")).unwrap(), b"one\n");
}

#[test]
fn linked_fetch_pull_previews_then_replaces_source() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (writer, clone) = setup(tmp.path(), true);
    upstream_moves(&writer);
    verified_source(&clone, &tmp.path().join("source.git"));
    let lookup = FakeBranchRef {
        tip: branch_tip(&writer),
        calls: Cell::new(0),
    };
    let before = head_id(&clone);
    let result = fetch_and_pull_and_refresh(&clone, "origin", None, &lookup)
        .expect_err("explicit confirmation");
    let PullError::SourceUpdate(plan) = result else {
        panic!("expected source preview: {result:?}")
    };
    assert_eq!(head_id(&clone), before, "preview never replaces");
    crate::git::apply_source_update(&plan, &lookup).expect("confirmed replacement");
    let repo = git2::Repository::open(&clone).expect("repo");
    let head = repo.head().expect("head").peel_to_commit().expect("commit");
    assert_eq!(head.parent_count(), 1, "the pull tip is not a merge");
    let source = head;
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
        Some("Old"),
        "source replacement does not rewrite About metadata"
    );
    let lines = log_lines(&clone);
    assert!(lines.is_empty(), "no legacy Pull metadata operation");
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
fn source_tip_timeout_refuses_replacement() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (writer, clone) = setup(tmp.path(), true);
    upstream_moves(&writer);
    verified_source(&clone, &tmp.path().join("source.git"));
    let before = head_id(&clone);
    assert!(fetch_and_pull_and_refresh(&clone, "origin", None, &Fake::timed_out()).is_err());
    assert_eq!(head_id(&clone), before, "unverified source never replaces");
    assert!(!clone.join("NEW.md").exists());
    assert_eq!(
        head_record(&clone).about.as_deref(),
        Some("Old"),
        "nothing refreshed"
    );
    let lines = log_lines(&clone);
    assert!(lines.is_empty());
}

fn assert_rate_limited_source_preserves_checkout(continue_pull: bool) {
    for (status, remaining) in [(403, Some(0)), (429, None)] {
        let tmp = tempfile::tempdir().expect("tmp");
        let (writer, clone) = setup(tmp.path(), true);
        upstream_moves(&writer);
        verified_source(&clone, &tmp.path().join("source.git"));
        let before = head_id(&clone);
        let index = fs::read(clone.join(".git/index")).expect("index");
        let disk = fs::read(clone.join("README.md")).expect("readme");
        let state = fs::read(clone.join(".git/git-manager/clone.json")).expect("clone state");
        let lookup = RateLimitedRef { status, remaining };
        let result = if continue_pull {
            fetch_and_continue_pull_and_refresh(&clone, "origin", None, &lookup)
        } else {
            fetch_and_pull_and_refresh(&clone, "origin", None, &lookup).map(ContinuePull::Pulled)
        };
        let error = result.expect_err("unverified source must refuse");
        assert!(matches!(error, PullError::SourceVerification(_)));
        assert!(
            error.to_string().contains("rate limit"),
            "HTTP {status}: source verification must explain the anonymous API rate limit, got {error}"
        );
        assert_eq!(head_id(&clone), before);
        assert_eq!(fs::read(clone.join(".git/index")).unwrap(), index);
        assert_eq!(fs::read(clone.join("README.md")).unwrap(), disk);
        assert_eq!(
            fs::read(clone.join(".git/git-manager/clone.json")).unwrap(),
            state
        );
        assert!(!clone.join("NEW.md").exists());
        assert!(!clone.join(".git/git-manager/source-update.json").exists());
        assert!(!fs::read_dir(clone.join(".git/git-manager"))
            .unwrap()
            .any(|entry| entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("source-backup-")));
    }
}

#[test]
fn rate_limited_source_update_reports_cause_without_replacing() {
    assert_rate_limited_source_preserves_checkout(false);
}

#[test]
fn rate_limited_source_continue_reports_cause_without_replacing() {
    assert_rate_limited_source_preserves_checkout(true);
}

#[test]
fn unchanged_source_update_makes_no_commit() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (_writer, clone) = setup(tmp.path(), true);
    let before = head_id(&clone);
    verified_source(&clone, &tmp.path().join("source.git"));
    let lookup = FakeBranchRef {
        tip: before,
        calls: Cell::new(0),
    };
    let pulled = fetch_and_pull_and_refresh(&clone, "origin", None, &lookup).expect("pull");
    assert_eq!(
        pulled,
        PullResult::FastForward,
        "nothing new reads as a fast-forward"
    );
    assert_eq!(head_id(&clone), before, "no clone-data commit");
    let lines = log_lines(&clone);
    assert!(lines.is_empty(), "no legacy metadata refresh");
}

#[test]
fn continue_route_uses_source_update_policy() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (_writer, clone) = setup(tmp.path(), true);
    let before = head_id(&clone);
    verified_source(&clone, &tmp.path().join("source.git"));
    let lookup = FakeBranchRef {
        tip: before,
        calls: Cell::new(0),
    };
    let pulled =
        fetch_and_continue_pull_and_refresh(&clone, "origin", None, &lookup).expect("continue");
    assert_eq!(pulled, ContinuePull::Current);
    assert_eq!(head_id(&clone), before, "refresh does not create a commit");
    assert_eq!(head_record(&clone).about.as_deref(), Some("Old"));
    assert!(log_lines(&clone).is_empty());
}

fn assert_current_source_needs_no_api(continue_pull: bool) {
    let tmp = tempfile::tempdir().unwrap();
    let (_, clone) = setup(tmp.path(), true);
    verified_source(&clone, &tmp.path().join("source.git"));
    fs::write(clone.join("README.md"), b"staged edit\n").unwrap();
    git(&clone, &["add", "README.md"]);
    fs::write(
        clone.join("README.md"),
        b"local edit without incoming commits\n",
    )
    .unwrap();
    fs::write(clone.join("local-only"), b"retain\n").unwrap();
    let head = head_id(&clone);
    let index = fs::read(clone.join(".git/index")).unwrap();
    let lookup = Fake::timed_out();
    let result = if continue_pull {
        fetch_and_continue_pull_and_refresh(&clone, "origin", None, &lookup)
    } else {
        fetch_and_pull_and_refresh(&clone, "origin", None, &lookup).map(ContinuePull::Pulled)
    };
    assert!(
        result.is_ok(),
        "a successful fetch already equal to HEAD must report current without replacement-only API evidence: {result:?}"
    );
    if continue_pull {
        assert_eq!(result.unwrap(), ContinuePull::Current);
    }
    assert_eq!(lookup.1.get(), 0, "no replacement means no API request");
    assert_eq!(head_id(&clone), head);
    assert_eq!(fs::read(clone.join(".git/index")).unwrap(), index);
    assert_eq!(
        fs::read(clone.join("README.md")).unwrap(),
        b"local edit without incoming commits\n"
    );
    assert_eq!(fs::read(clone.join("local-only")).unwrap(), b"retain\n");
    assert!(!clone.join(".git/git-manager/source-update.json").exists());
}

#[test]
fn current_source_update_does_not_require_api() {
    assert_current_source_needs_no_api(false);
}

#[test]
fn current_source_continue_does_not_require_api() {
    assert_current_source_needs_no_api(true);
}

#[test]
fn repair_preview_refuses_forged_legacy_message() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (writer, clone) = setup(tmp.path(), true);
    fs::create_dir_all(clone.join(".git-mgr/data")).expect("metadata dir");
    let record = CloneRecord {
        source: acme(),
        about: Some("Old".into()),
        stars: Some(1),
    };
    fs::write(clone.join(".git-mgr/data/clone.json"), record.body()).expect("metadata");
    git(&clone, &["add", ".git-mgr/data/clone.json"]);
    git(
        &clone,
        &[
            "commit",
            "-q",
            "-m",
            concat!(
                "chore(git-mgr): record the clone source\n\n",
                "Automated commit made by Git Manager when it cloned this repository from\n",
                "github.com/acme/app. It records the clone source, About text and stars\n",
                "in .git-mgr/data/clone.json.\n\n",
                "Files:\n- .git-mgr/data/clone.json\n\nGit Manager 0.6.0\n\n",
                "Important user notes\n\nGenerated-by: Git Manager"
            ),
        ],
    );
    upstream_moves(&writer);
    git(&clone, &["fetch", "-q", "origin"]);
    let repo = git2::Repository::open(&clone).expect("repo");
    repo.remote_set_url("origin", "https://github.com/acme/app.git")
        .expect("configure source");
    let tip = branch_tip(&writer);
    let observation = crate::git::FetchObservation::for_test(&repo, "origin", tip);
    let error =
        crate::git::pull_upstream_with_fetch(&clone, Some(&observation)).expect_err("divergence");
    let PullError::LinkedDivergence(review) = error else {
        panic!("expected divergence review, got {error}");
    };
    let lookup = FakeBranchRef {
        tip,
        calls: Cell::new(0),
    };
    assert!(
        review.revalidate_preview_inputs(&repo, &lookup).is_err(),
        "extra user-authored commit text must invalidate the repair preview"
    );
}

fn eligible_preview(
    root: &Path,
) -> (
    PathBuf,
    git2::Repository,
    crate::git::DivergenceReview,
    FakeBranchRef,
) {
    eligible_preview_with(root, upstream_moves)
}

fn eligible_preview_with(
    root: &Path,
    move_upstream: impl FnOnce(&Path),
) -> (
    PathBuf,
    git2::Repository,
    crate::git::DivergenceReview,
    FakeBranchRef,
) {
    let (writer, clone) = setup(root, true);
    fs::create_dir_all(clone.join(".git-mgr/data")).expect("metadata dir");
    let record = CloneRecord {
        source: acme(),
        about: Some("Old".into()),
        stars: Some(1),
    };
    fs::write(clone.join(".git-mgr/data/clone.json"), record.body()).expect("metadata");
    git(&clone, &["add", ".git-mgr/data/clone.json"]);
    git(
        &clone,
        &[
            "commit",
            "-q",
            "-m",
            concat!(
                "chore(git-mgr): record the clone source\n\n",
                "Automated commit made by Git Manager when it cloned this repository from\n",
                "github.com/acme/app. It records the clone source, About text and stars\n",
                "in .git-mgr/data/clone.json.\n\n",
                "Files:\n- .git-mgr/data/clone.json\n\nGit Manager 0.6.0\n\n",
                "Generated-by: Git Manager"
            ),
        ],
    );
    move_upstream(&writer);
    git(&clone, &["fetch", "-q", "origin"]);
    let repo = git2::Repository::open(&clone).expect("repo");
    repo.remote_set_url("origin", "https://github.com/acme/app.git")
        .expect("configure source");
    let tip = branch_tip(&writer);
    let observation = crate::git::FetchObservation::for_test(&repo, "origin", tip);
    let error =
        crate::git::pull_upstream_with_fetch(&clone, Some(&observation)).expect_err("divergence");
    let PullError::LinkedDivergence(review) = error else {
        panic!("expected divergence review, got {error}");
    };
    let lookup = FakeBranchRef {
        tip,
        calls: Cell::new(0),
    };
    (clone, repo, *review, lookup)
}

#[test]
fn repair_preview_refuses_skip_worktree() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (clone, repo, review, lookup) = eligible_preview(tmp.path());
    git(&clone, &["update-index", "--skip-worktree", "README.md"]);
    fs::write(clone.join("README.md"), "hidden local work\n").expect("tracked edit");
    assert!(
        review.revalidate_preview_inputs(&repo, &lookup).is_err(),
        "skip-worktree must invalidate repair even when it hides a tracked edit"
    );
}

#[test]
fn repair_preview_refuses_split_index() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (clone, _repo, review, lookup) = eligible_preview(tmp.path());
    git(&clone, &["update-index", "--split-index"]);
    let repo = git2::Repository::open(&clone).expect("repo");
    let index_error = repo.index().err().expect("split index must be unsupported");
    assert!(
        index_error.message().contains("'link'"),
        "unexpected split-index error: {index_error}"
    );
    assert!(
        review.revalidate_preview_inputs(&repo, &lookup).is_err(),
        "split index must invalidate the repair preview"
    );
}

#[test]
fn repair_preview_refuses_untracked_cache_index() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (clone, _repo, review, lookup) = eligible_preview(tmp.path());
    git(&clone, &["update-index", "--untracked-cache"]);
    let bytes = fs::read(clone.join(".git/index")).expect("index");
    assert!(
        bytes.windows(4).any(|window| window == b"UNTR"),
        "fixture has untracked cache"
    );
    let repo = git2::Repository::open(&clone).expect("repo");
    assert!(
        review.revalidate_preview_inputs(&repo, &lookup).is_err(),
        "untracked-cache index must invalidate the repair preview"
    );
}

#[test]
fn repair_preview_refuses_index_v4() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (clone, _repo, review, lookup) = eligible_preview(tmp.path());
    git(&clone, &["update-index", "--index-version", "4"]);
    let bytes = fs::read(clone.join(".git/index")).expect("index");
    assert_eq!(&bytes[4..8], &4u32.to_be_bytes(), "fixture is index v4");
    let repo = git2::Repository::open(&clone).expect("repo");
    assert!(
        review.revalidate_preview_inputs(&repo, &lookup).is_err(),
        "index v4 must invalidate the repair preview"
    );
}

#[test]
fn repair_preview_revalidates_eligible_history() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (clone, repo, review, lookup) = eligible_preview(tmp.path());
    assert!(
        review.revalidate_preview_inputs(&repo, &lookup).is_ok(),
        "unchanged eligible preview inputs should revalidate"
    );
    fs::write(clone.join("README.md"), "unsaved work\n").expect("tracked edit");
    assert!(
        review.revalidate_preview_inputs(&repo, &lookup).is_err(),
        "tracked edits must invalidate the repair preview"
    );
}

#[test]
fn repair_preview_refuses_changed_head() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (clone, repo, review, lookup) = eligible_preview(tmp.path());
    git(
        &clone,
        &["commit", "-q", "--allow-empty", "-m", "new local work"],
    );
    let error = review
        .revalidate_preview_inputs(&repo, &lookup)
        .expect_err("a new local commit must invalidate the repair preview");
    assert!(
        error.message().contains("fetch context changed"),
        "unexpected refusal: {error}"
    );
}

#[test]
fn repair_preview_refuses_stat_hidden_edit() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (clone, _repo, review, lookup) = eligible_preview(tmp.path());
    git(&clone, &["config", "core.trustctime", "false"]);
    git(&clone, &["config", "core.checkStat", "minimal"]);
    let path = clone.join("README.md");
    let modified = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .expect("tracked file")
        .set_times(fs::FileTimes::new().set_modified(modified))
        .expect("set old mtime");
    git(&clone, &["update-index", "--refresh"]);
    fs::write(&path, "two\n").expect("local edit");
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .expect("tracked file")
        .set_times(fs::FileTimes::new().set_modified(modified))
        .expect("restore mtime");
    let status = std::process::Command::new("git")
        .args(["status", "--porcelain", "--untracked-files=no"])
        .current_dir(&clone)
        .output()
        .expect("git status");
    assert!(status.status.success(), "git status failed");
    assert!(
        status.stdout.is_empty(),
        "fixture must fool Git's stat cache"
    );
    let repo = git2::Repository::open(&clone).expect("repo");
    assert!(
        review.revalidate_preview_inputs(&repo, &lookup).is_err(),
        "hidden tracked bytes must invalidate the repair preview"
    );
}

#[test]
fn repair_preview_refuses_hidden_mode_change() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = tempfile::tempdir().expect("tmp");
    let (clone, _repo, review, lookup) = eligible_preview(tmp.path());
    git(&clone, &["config", "core.filemode", "false"]);
    fs::set_permissions(clone.join("README.md"), fs::Permissions::from_mode(0o755))
        .expect("change mode");
    let status = std::process::Command::new("git")
        .args(["status", "--porcelain", "--untracked-files=no"])
        .current_dir(&clone)
        .output()
        .expect("git status");
    assert!(status.status.success(), "git status failed");
    assert!(
        status.stdout.is_empty(),
        "fixture must hide the mode change"
    );
    let repo = git2::Repository::open(&clone).expect("repo");
    assert!(
        review.revalidate_preview_inputs(&repo, &lookup).is_err(),
        "hidden executable-bit changes must invalidate the repair preview"
    );
}

#[test]
fn repair_preview_refuses_hardlinked_tracked_file() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (clone, _repo, review, lookup) = eligible_preview(tmp.path());
    fs::hard_link(clone.join("README.md"), tmp.path().join("outside-link")).expect("hard link");
    let status = std::process::Command::new("git")
        .args(["status", "--porcelain", "--untracked-files=no"])
        .current_dir(&clone)
        .output()
        .expect("git status");
    assert!(status.status.success(), "git status failed");
    assert!(status.stdout.is_empty(), "fixture must be clean to Git");
    let repo = git2::Repository::open(&clone).expect("repo");
    assert!(
        review.revalidate_preview_inputs(&repo, &lookup).is_err(),
        "a hard-linked tracked file must invalidate the repair preview"
    );
}

#[test]
fn repair_preview_refuses_missing_target_blob() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (clone, repo, review, lookup) = eligible_preview(tmp.path());
    let target = repo.find_commit(review.upstream).expect("target");
    let tree = target.tree().expect("target tree");
    let oid = tree
        .get_path(Path::new("NEW.md"))
        .expect("target file")
        .id();
    assert!(repo.find_blob(oid).is_ok(), "fixture blob must exist");
    let text = oid.to_string();
    let loose = clone.join(".git/objects").join(&text[..2]).join(&text[2..]);
    fs::remove_file(loose).expect("remove fixture's loose target blob");
    let reopened = git2::Repository::open(&clone).expect("repo");
    assert!(
        reopened.find_blob(oid).is_err(),
        "target blob must be missing"
    );
    assert!(
        review
            .revalidate_preview_inputs(&reopened, &lookup)
            .is_err(),
        "a missing target blob must invalidate the repair preview"
    );
}

#[test]
fn repair_preview_refuses_autocrlf() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (_clone, repo, review, lookup) = eligible_preview(tmp.path());
    repo.config()
        .expect("config")
        .set_bool("core.autocrlf", true)
        .expect("autocrlf");
    assert!(
        review.revalidate_preview_inputs(&repo, &lookup).is_err(),
        "automatic CRLF conversion must invalidate the repair preview"
    );
    repo.config()
        .expect("config")
        .set_str("core.autocrlf", "input")
        .expect("input conversion");
    assert!(
        review.revalidate_preview_inputs(&repo, &lookup).is_err(),
        "input conversion must invalidate the repair preview"
    );
}

#[test]
fn repair_preview_refuses_checkout_filter_attribute() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (clone, _repo, review, lookup) = eligible_preview(tmp.path());
    fs::write(
        clone.join(".git/info/attributes"),
        "NEW.md filter=example\n",
    )
    .expect("attributes");
    let repo = git2::Repository::open(&clone).expect("repo");
    assert!(
        review.revalidate_preview_inputs(&repo, &lookup).is_err(),
        "checkout filter attributes must invalidate the repair preview"
    );
}

#[test]
fn repair_preview_refuses_conversion_attributes() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (clone, _repo, review, lookup) = eligible_preview(tmp.path());
    for attribute in [
        "text",
        "eol=crlf",
        "crlf",
        "ident",
        "working-tree-encoding=UTF-16",
    ] {
        fs::write(
            clone.join(".git/info/attributes"),
            format!("NEW.md {attribute}\n"),
        )
        .expect("attributes");
        let repo = git2::Repository::open(&clone).expect("repo");
        assert!(
            review.revalidate_preview_inputs(&repo, &lookup).is_err(),
            "checkout conversion attribute {attribute} must invalidate the repair preview"
        );
    }
}

#[test]
fn repair_preview_refuses_target_attribute_change() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (_clone, repo, review, lookup) = eligible_preview_with(tmp.path(), |writer| {
        fs::write(writer.join(".gitattributes"), "*.md filter=example\n").expect("attributes");
        upstream_moves(writer);
    });
    assert!(
        review.revalidate_preview_inputs(&repo, &lookup).is_err(),
        "target attribute changes must invalidate the repair preview"
    );
}

#[test]
fn repair_preview_refuses_target_symlink() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (_clone, repo, review, lookup) = eligible_preview_with(tmp.path(), |writer| {
        std::os::unix::fs::symlink("README.md", writer.join("link")).expect("symlink");
        upstream_moves(writer);
    });
    assert!(
        review.revalidate_preview_inputs(&repo, &lookup).is_err(),
        "target symlinks must invalidate the repair preview"
    );
}

#[test]
fn source_update_rechecks_source_tip() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (writer, clone) = setup(tmp.path(), true);
    fs::write(clone.join("LOCAL.md"), "local\n").expect("local");
    git(&clone, &["add", "-A"]);
    git(&clone, &["commit", "-q", "-m", "local"]);
    upstream_moves(&writer);
    verified_source(&clone, &tmp.path().join("source.git"));
    let lookup = FakeBranchRef {
        tip: branch_tip(&writer),
        calls: Cell::new(0),
    };
    let error = fetch_and_pull_and_refresh(&clone, "origin", None, &lookup)
        .expect_err("divergent linked histories must open review");
    let PullError::SourceUpdate(plan) = error else {
        panic!("expected source preview, got {error}");
    };
    let changed = FakeBranchRef {
        tip: git2::Oid::from_bytes(&[0; 20]).expect("mismatch OID"),
        calls: Cell::new(0),
    };
    assert!(
        crate::git::apply_source_update(&plan, &changed).is_err(),
        "a moved source tip must invalidate the preview"
    );
    crate::git::apply_source_update(&plan, &lookup).expect("unchanged source applies");
}

#[test]
fn source_update_rejects_tracking_change_during_tip_check() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (writer, clone) = setup(tmp.path(), true);
    fs::write(clone.join("LOCAL.md"), "local\n").expect("local");
    git(&clone, &["add", "-A"]);
    git(&clone, &["commit", "-q", "-m", "local"]);
    upstream_moves(&writer);
    verified_source(&clone, &tmp.path().join("source.git"));
    let tip = branch_tip(&writer);
    let lookup = FakeBranchRef {
        tip,
        calls: Cell::new(0),
    };
    let error = fetch_and_pull_and_refresh(&clone, "origin", None, &lookup)
        .expect_err("divergent linked histories must open review");
    let PullError::SourceUpdate(plan) = error else {
        panic!("expected source preview, got {error}");
    };
    let changing = ChangingBranchRef {
        answer: FakeBranchRef {
            tip,
            calls: Cell::new(0),
        },
        clone: clone.clone(),
        replacement: head_id(&clone),
    };
    assert!(
        crate::git::apply_source_update(&plan, &changing).is_err(),
        "a tracking ref changed during lookup must invalidate the review"
    );
    assert_eq!(changing.answer.calls.get(), 1);
}

#[test]
fn continue_pull_route_carries_same_fetch_observation() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (writer, clone) = setup(tmp.path(), true);
    fs::write(clone.join("LOCAL.md"), "local\n").expect("local");
    git(&clone, &["add", "-A"]);
    git(&clone, &["commit", "-q", "-m", "local"]);
    upstream_moves(&writer);
    verified_source(&clone, &tmp.path().join("source.git"));

    let lookup = FakeBranchRef {
        tip: branch_tip(&writer),
        calls: Cell::new(0),
    };
    let error = fetch_and_continue_pull_and_refresh(&clone, "origin", None, &lookup)
        .expect_err("divergent linked histories must open review");
    let PullError::SourceUpdate(plan) = error else {
        panic!("expected source preview, got {error}");
    };
    assert_eq!(plan.target, branch_tip(&writer));
    crate::git::apply_source_update(&plan, &lookup).expect("confirmed continue-route replacement");
    assert_eq!(
        lookup.calls.get(),
        2,
        "same-fetch corroboration and pre-apply branch check"
    );
}

#[test]
fn continue_pull_route_rejects_unconfirmed_fetch_tip() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (writer, clone) = setup(tmp.path(), true);
    fs::write(clone.join("LOCAL.md"), "local\n").expect("local");
    git(&clone, &["add", "-A"]);
    git(&clone, &["commit", "-q", "-m", "local"]);
    upstream_moves(&writer);
    verified_source(&clone, &tmp.path().join("source.git"));
    let before_head = head_id(&clone);
    let before_index = fs::read(clone.join(".git").join("index")).expect("index");
    let lookup = FakeBranchRef {
        tip: git2::Oid::from_bytes(&[0; 20]).expect("mismatch OID"),
        calls: Cell::new(0),
    };

    let error = fetch_and_continue_pull_and_refresh(&clone, "origin", None, &lookup)
        .expect_err("divergent linked histories must open review");
    assert!(
        matches!(error, PullError::SourceVerification(_)),
        "unverified tip cannot offer replacement"
    );
    assert!(error.to_string().contains("differs between the fetch"));
    assert_eq!(head_id(&clone), before_head, "review does not move HEAD");
    assert_eq!(
        fs::read(clone.join(".git").join("index")).expect("index"),
        before_index,
        "review does not change the index"
    );
    assert_eq!(
        lookup.calls.get(),
        1,
        "one API ref check for eligible fetch"
    );
}

#[test]
fn continue_pull_route_skips_branch_lookup_without_refspec_mapping() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (_writer, clone) = setup(tmp.path(), true);
    let repo = git2::Repository::open(&clone).expect("repo");
    let mut config = repo.config().expect("config");
    config
        .remove("remote.origin.fetch")
        .expect("remove default fetch mapping");
    config
        .set_str(
            "remote.origin.fetch",
            "+refs/heads/other:refs/remotes/origin/other",
        )
        .expect("fetch mapping");
    let refspecs = repo
        .find_remote("origin")
        .expect("origin")
        .fetch_refspecs()
        .expect("fetch refspecs");
    let refspecs: Vec<String> = refspecs
        .iter_bytes()
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .collect();
    assert_eq!(
        refspecs,
        ["+refs/heads/other:refs/remotes/origin/other"],
        "fixture must not map the configured source branch"
    );
    assert!(
        crate::git::fetch_for_pull(&clone, "origin", None)
            .expect("fetch")
            .is_none(),
        "unmapped fetch should not return an observation"
    );
    let lookup = FakeBranchRef {
        tip: branch_tip(&clone),
        calls: Cell::new(0),
    };

    fetch_and_continue_pull_and_refresh(&clone, "origin", None, &lookup)
        .expect_err("stale tracking ref must not substitute for same-fetch evidence");

    assert_eq!(
        lookup.calls.get(),
        0,
        "an ineligible refspec context must not make the branch-tip API request"
    );
}

#[test]
fn pull_update_log_keeps_the_last_200_lines() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (_writer, clone) = setup(tmp.path(), true);
    let path = clone.join(".git").join(PULL_UPDATE_LOG_REL);
    fs::create_dir_all(path.parent().expect("dir")).expect("dir");
    let old: String = (0..250).map(|n| format!("old {n}\n")).collect();
    fs::write(&path, old).expect("seed");
    record_pull_update(&clone, &acme(), &RefreshOutcome::Unchanged);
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
