use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::worktree::clone_record::write_clone_json;

fn acme() -> GithubRepoRef {
    GithubRepoRef {
        owner: "acme".into(),
        name: "app".into(),
    }
}

fn run_git(dir: &Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .status()
        .expect("git");
    assert!(status.success(), "git {args:?}");
}

fn bare(root: &Path, name: &str) -> PathBuf {
    let path = root.join(name);
    git2::Repository::init_bare(&path).expect("bare");
    path
}

fn url_of(path: &Path) -> String {
    format!("file://{}", path.display())
}

/// A linked clone: one commit holding clone.json for acme/app, origin
/// named `origin` at https://github.com/acme/app.git, rewritten to the
/// local bare `source` so a real push would land there.
fn linked_clone(root: &Path) -> (PathBuf, PathBuf) {
    let source = bare(root, "source.git");
    let work = root.join("work");
    fs::create_dir_all(&work).expect("dir");
    run_git(&work, &["init", "-q", "-b", "main"]);
    run_git(&work, &["config", "user.name", "Tester"]);
    run_git(&work, &["config", "user.email", "tester@example.test"]);
    let record = CloneRecord {
        source: acme(),
        about: Some("About".into()),
        stars: Some(3),
    };
    write_clone_json(&work, &record).expect("clone.json");
    fs::write(work.join("README.md"), "hi\n").expect("readme");
    run_git(&work, &["add", "-A"]);
    run_git(&work, &["commit", "-q", "-m", "init"]);
    run_git(
        &work,
        &["remote", "add", "origin", "https://github.com/acme/app.git"],
    );
    let rewrite_key = format!("url.{}.insteadOf", url_of(&source));
    run_git(
        &work,
        &["config", &rewrite_key, "https://github.com/acme/app"],
    );
    (work, source)
}

fn branch_tip(bare: &Path) -> Option<git2::Oid> {
    let repo = git2::Repository::open_bare(bare).expect("open");
    repo.refname_to_id("refs/heads/main").ok()
}

#[test]
fn linked_clone_refuses_push_to_the_source() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (work, source) = linked_clone(tmp.path());
    let err = push_current_branch_guarded(&work, None, None, None).expect_err("refused");
    assert!(
        err.message().contains("cloned from"),
        "clear reason: {}",
        err.message()
    );
    assert!(
        err.message().contains("github.com/acme/app"),
        "names the source"
    );
    assert_eq!(branch_tip(&source), None, "nothing reached the source");
}

#[test]
fn push_guard_matches_url_not_name() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (work, source) = linked_clone(tmp.path());
    run_git(&work, &["remote", "rename", "origin", "mine"]);
    let reason = push_guard_reason(&work).expect("renamed remote still refused");
    assert!(
        reason.contains("\u{201c}mine\u{201d}"),
        "names the remote: {reason}"
    );
    assert!(push_current_branch_guarded(&work, None, None, None).is_err());
    assert_eq!(branch_tip(&source), None);
}

#[test]
fn push_guard_normalizes_urls_and_pushurl() {
    for url in [
        "https://github.com/acme/app",
        "https://GitHub.com/Acme/App.git/",
        "http://github.com/acme/app/",
        "ssh://git@github.com/acme/app.git",
        "git@github.com:acme/app.git",
        "https://token@github.com/acme/app",
    ] {
        assert_eq!(normalize_remote_url(url), "github.com/acme/app", "{url}");
    }
    let tmp = tempfile::tempdir().expect("tmp");
    let (work, _source) = linked_clone(tmp.path());
    let own = bare(tmp.path(), "own.git");
    run_git(&work, &["remote", "set-url", "origin", &url_of(&own)]);
    assert_eq!(push_guard_reason(&work), None, "own remote may push");
    run_git(
        &work,
        &[
            "config",
            "remote.origin.pushurl",
            "https://github.com/Acme/App/",
        ],
    );
    assert!(
        push_guard_reason(&work).is_some(),
        "pushurl at the source is refused"
    );
    run_git(&work, &["config", "--unset", "remote.origin.pushurl"]);
    run_git(&work, &["remote", "set-url", "origin", "gh:acme/app"]);
    run_git(
        &work,
        &["config", "url.https://github.com/.insteadOf", "gh:"],
    );
    assert!(
        push_guard_reason(&work).is_some(),
        "insteadOf to the source is refused"
    );
    run_git(
        &work,
        &["config", "--unset", "url.https://github.com/.insteadOf"],
    );
    run_git(
        &work,
        &["config", "url.git@github.com:.pushInsteadOf", "gh:"],
    );
    assert!(
        push_guard_reason(&work).is_some(),
        "pushInsteadOf to the source is refused"
    );
}

#[test]
fn push_guard_checks_every_candidate_remote() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (work, _source) = linked_clone(tmp.path());
    let own = bare(tmp.path(), "own.git");
    run_git(&work, &["remote", "rename", "origin", "a-source"]);
    run_git(&work, &["remote", "add", "own", &url_of(&own)]);
    assert!(
        check_remote(&work, "a-source").is_err(),
        "second name at the source"
    );
    assert_eq!(
        check_remote(&work, "own"),
        Ok(()),
        "a non-source remote is allowed"
    );
    let reason = push_guard_reason(&work).expect("no upstream: the default remote is the source");
    assert!(reason.contains("a-source"), "{reason}");
    run_git(&work, &["push", "-q", "-u", "own", "main"]);
    assert_eq!(push_guard_reason(&work), None, "upstream on own remote");
    assert!(push_current_branch_guarded(&work, None, None, None).is_ok());
}

#[test]
fn push_guard_holds_after_detach() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (work, source) = linked_clone(tmp.path());
    let own = bare(tmp.path(), "own.git");
    run_git(&work, &["remote", "set-url", "origin", &url_of(&own)]);
    let (remote, _) = push_current_branch_guarded(&work, None, None, None).expect("own remote");
    assert_eq!(remote, "origin");
    let repo = git2::Repository::open_bare(&own).expect("own");
    let tree = repo
        .find_commit(branch_tip(&own).expect("pushed"))
        .and_then(|commit| commit.tree())
        .expect("tree");
    assert!(
        tree.get_path(Path::new(CLONE_JSON_REL)).is_ok(),
        "clone.json travels with a detached push"
    );
    fs::remove_file(clone_json_path(&work)).expect("rm");
    run_git(
        &work,
        &["remote", "add", "back", "https://github.com/acme/app"],
    );
    assert!(
        check_remote(&work, "back").is_err(),
        "the source stays refused after Detach"
    );
    assert_eq!(branch_tip(&source), None);
}

#[test]
fn plain_repo_is_never_guarded() {
    let tmp = tempfile::tempdir().expect("tmp");
    let work = tmp.path().join("plain");
    fs::create_dir_all(&work).expect("dir");
    run_git(&work, &["init", "-q", "-b", "main"]);
    run_git(
        &work,
        &["remote", "add", "origin", "https://github.com/acme/app.git"],
    );
    assert_eq!(
        check_remote(&work, "origin"),
        Ok(()),
        "no clone.json, no guard"
    );
}

#[test]
fn push_back_copy_names_remote_and_source() {
    let refused = PushBackRefused {
        remote: "origin".into(),
        source: acme(),
    };
    assert_eq!(
        refused.reason(),
        "Push refused: remote \u{201c}origin\u{201d} points at github.com/acme/app, the repository this one was cloned \
         from. Git Manager never pushes back to the source. Add your own remote to push."
    );
}

const REPO_WATCH: &str = include_str!("../../app/window/repo_watch.rs");

fn confirm_push_body() -> &'static str {
    let start = REPO_WATCH
        .find("pub(crate) fn confirm_push_existing(")
        .expect("confirm_push_existing");
    let rest = &REPO_WATCH[start..];
    let end = rest[1..]
        .find("\npub(crate) fn ")
        .map_or(rest.len(), |at| at + 1);
    &rest[..end]
}

#[test]
fn push_worker_goes_through_the_guard() {
    assert!(
        REPO_WATCH.contains("push_guard::push_current_branch_guarded("),
        "the Push worker pushes through the guard"
    );
    assert!(
        !REPO_WATCH.contains("git::push_current_branch_with_progress("),
        "no unguarded push is left in the Push worker"
    );
}

#[test]
fn push_reason_toasts_before_the_fetch() {
    let body = confirm_push_body();
    let guard = body
        .find("push_guard::push_guard_reason(path)")
        .expect("Push asks the guard first");
    let fetch = body
        .find("github_https_session_is_corrupt")
        .expect("session check");
    assert!(guard < fetch, "the reason shows before any network step");
    assert!(
        body[guard..fetch].contains("adw::Toast::new(&reason)"),
        "the reason is the toast text"
    );
    assert!(body[guard..fetch].contains("return;"), "nothing is pushed");
}

#[test]
fn refused_push_error_text_is_the_reason() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (work, _source) = linked_clone(tmp.path());
    let reason = push_guard_reason(&work).expect("refused");
    let err = push_current_branch_guarded(&work, None, None, None).expect_err("refused");
    assert_eq!(
        err.to_string(),
        reason,
        "the worker's error text is the same reason"
    );
}

#[test]
fn push_guard_module_is_compiled_in() {
    let module = include_str!("../mod.rs");
    assert!(
        module.contains("pub(crate) mod preview_scroll;\npub(crate) mod push_guard;\n"),
        "push_guard has no cfg(test) gate"
    );
    assert!(
        !module.contains("when Push runs on a cloned repository"),
        "the stale step 11 comment is gone"
    );
    assert!(
        module.contains("\n\npub(crate) mod clone_record;\n"),
        "clone_record is compiled in"
    );
}
