use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::git::{
    classify_push_readiness, commit_index, pull_upstream, PushReadiness, PushRefusal,
};
use crate::github::GithubRepoRef;
use crate::worktree::clone_record::{clone_json_path, write_clone_json, CloneRecord};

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
    let status = std::process::Command::new("git")
        .arg("--git-dir")
        .arg(&path)
        .args(["symbolic-ref", "HEAD", "refs/heads/main"])
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .status()
        .expect("git");
    assert!(status.success(), "bare HEAD");
    path
}

fn url_of(path: &Path) -> String {
    format!("file://{}", path.display())
}

/// A linked clone: one commit holding clone.json for acme/app, origin
/// named `origin` at https://github.com/acme/app.git.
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
    (work, source)
}

fn branch_tip(bare_path: &Path) -> Option<git2::Oid> {
    let repo = git2::Repository::open_bare(bare_path).expect("open");
    repo.refname_to_id("refs/heads/main").ok()
}

fn assert_refused(work: &Path) {
    let ready = classify_push_readiness(work).expect("classify");
    match ready {
        PushReadiness::Refused(PushRefusal::LinkedClone { source }) => {
            assert_eq!(source, acme());
        }
        other => panic!("expected Refused, got {other:?}"),
    }
    let again = classify_push_readiness(work).expect("classify");
    assert!(!again.may_push(), "a linked clone may not push");
}

const REPO_WATCH: &str = include_str!("../app/window/repo_watch.rs");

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
fn push_guard_module_is_compiled_in() {
    let module = include_str!("mod.rs");
    assert!(
        module.contains("pub(crate) mod push_guard;\n")
            && !module.contains("#[cfg(test)]\npub(crate) mod push_guard"),
        "push_guard has no cfg(test) gate"
    );
    assert!(
        !module.contains("when Push runs on a cloned repository"),
        "the stale push-guard comment is gone"
    );
    assert!(
        module.contains("\n\npub(crate) mod clone_record;\n"),
        "clone_record is compiled in"
    );
}

/// Plain repos keep the old ahead/behind result.
#[test]
fn plain_repo_push_readiness_unchanged() {
    let tmp = tempfile::tempdir().expect("tmp");
    let work = tmp.path().join("plain");
    fs::create_dir_all(&work).expect("dir");
    run_git(&work, &["init", "-q", "-b", "main"]);
    run_git(&work, &["config", "user.name", "Tester"]);
    run_git(&work, &["config", "user.email", "tester@example.test"]);
    fs::write(work.join("README.md"), "hi\n").expect("readme");
    run_git(&work, &["add", "README.md"]);
    run_git(&work, &["commit", "-q", "-m", "init"]);
    let none = classify_push_readiness(&work).expect("no upstream");
    assert!(matches!(none, PushReadiness::NoUpstream { .. }), "{none:?}");
    assert!(none.may_push());
}

mod push_block {
    use super::*;

    const STATUS: &str = "This repository mirrors github.com/acme/app, so it can't push. \
         Detach it to push your own changes.";

    #[test]
    fn linked_clone_refuses_push_to_any_remote() {
        let tmp = tempfile::tempdir().expect("tmp");
        let (work, source) = linked_clone(tmp.path());
        assert_refused(&work);
        let err = push_current_branch_guarded(&work, None, None, None).expect_err("source");
        assert_eq!(err.to_string(), linked_push_status(&acme()));
        assert_eq!(branch_tip(&source), None, "nothing reached the source");

        run_git(&work, &["remote", "rename", "origin", "mine"]);
        assert_refused(&work);
        assert!(push_current_branch_guarded(&work, None, None, None).is_err());

        let own = bare(tmp.path(), "own.git");
        run_git(&work, &["remote", "add", "own", &url_of(&own)]);
        run_git(&work, &["push", "-q", "-u", "own", "main"]);
        fs::write(work.join("more.txt"), "x\n").expect("more");
        run_git(&work, &["add", "more.txt"]);
        run_git(&work, &["commit", "-q", "-m", "more"]);
        let before = branch_tip(&own);
        let err = push_current_branch_guarded(&work, None, None, None).expect_err("second");
        assert_eq!(err.to_string(), linked_push_status(&acme()));
        assert_eq!(branch_tip(&own), before, "the second remote got nothing");
        assert_refused(&work);

        run_git(&work, &["branch", "--unset-upstream"]);
        assert_refused(&work);
        fs::remove_file(clone_json_path(&work)).expect("rm worktree file");
        assert_refused(&work);
    }

    #[test]
    fn refused_checked_before_ahead_behind() {
        let tmp = tempfile::tempdir().expect("tmp");
        let (work, _source) = linked_clone(tmp.path());
        let own = bare(tmp.path(), "own.git");
        run_git(&work, &["remote", "set-url", "origin", &url_of(&own)]);
        run_git(&work, &["push", "-q", "-u", "origin", "main"]);
        let (ahead, behind) = crate::git::unpublished_ahead_behind(&work).expect("graph");
        assert_eq!((ahead, behind), (0, 0), "the link check is not about ahead");
        let ready = classify_push_readiness(&work).expect("classify");
        assert!(
            matches!(
                ready,
                PushReadiness::Refused(PushRefusal::LinkedClone { .. })
            ),
            "0 ahead is still refused, got {ready:?}"
        );
        assert!(!ready.may_push());
    }

    #[test]
    fn unlinked_repo_push_readiness_unchanged() {
        let tmp = tempfile::tempdir().expect("tmp");
        let origin = bare(tmp.path(), "origin.git");
        let work = tmp.path().join("plain");
        fs::create_dir_all(&work).expect("dir");
        run_git(&work, &["init", "-q", "-b", "main"]);
        run_git(&work, &["config", "user.name", "Tester"]);
        run_git(&work, &["config", "user.email", "tester@example.test"]);
        fs::write(work.join("README.md"), "hi\n").expect("readme");
        run_git(&work, &["add", "README.md"]);
        run_git(&work, &["commit", "-q", "-m", "init"]);
        run_git(&work, &["remote", "add", "origin", &url_of(&origin)]);
        run_git(&work, &["push", "-q", "-u", "origin", "main"]);
        let even = classify_push_readiness(&work).expect("even");
        assert!(matches!(even, PushReadiness::Even { .. }), "{even:?}");
        assert!(!even.may_push());
    }

    #[test]
    fn worker_refusal_text_matches_ui() {
        let tmp = tempfile::tempdir().expect("tmp");
        let (work, _source) = linked_clone(tmp.path());
        let err = push_current_branch_guarded(&work, None, None, None).expect_err("refused");
        assert_eq!(err.to_string(), linked_push_status(&acme()));
        assert_eq!(err.to_string(), STATUS);
    }

    #[test]
    fn linked_clone_refuses_commit_and_unconfirmed_pull() {
        let tmp = tempfile::tempdir().expect("tmp");
        let (work, source) = linked_clone(tmp.path());
        fs::write(work.join("local.txt"), "local\n").expect("local");
        run_git(&work, &["add", "local.txt"]);
        let repo = git2::Repository::open(&work).expect("repo");
        let head = repo.head().expect("head").target();
        let index = fs::read(repo.path().join("index")).expect("index");
        let error = commit_index(&work, "local edit").expect_err("linked commit refused");
        assert!(error.message().contains("Linked clones cannot commit"));
        assert_eq!(repo.head().expect("head").target(), head);
        assert_eq!(fs::read(repo.path().join("index")).expect("index"), index);
        run_git(&work, &["commit", "-q", "-m", "external local edit"]);
        let head = repo.head().expect("head").target();
        run_git(&work, &["remote", "set-url", "origin", &url_of(&source)]);
        run_git(&work, &["push", "-q", "-u", "origin", "main"]);
        let other = tmp.path().join("other");
        run_git(tmp.path(), &["clone", "-q", &url_of(&source), "other"]);
        run_git(&other, &["config", "user.name", "Tester"]);
        run_git(&other, &["config", "user.email", "tester@example.test"]);
        fs::write(other.join("up.txt"), "up\n").expect("up");
        run_git(&other, &["add", "up.txt"]);
        run_git(&other, &["commit", "-q", "-m", "upstream"]);
        run_git(&other, &["push", "-q", "origin", "main"]);
        run_git(&work, &["fetch", "-q", "origin"]);
        let error = pull_upstream(&work).expect_err("verified source preview required");
        assert!(error.to_string().contains("Update from source"));
        assert_eq!(repo.head().expect("head").target(), head);
        assert!(!work.join("up.txt").exists());
        assert_refused(&work);
    }

    #[test]
    fn detached_clone_allows_own_remotes_and_blocks_original_source() {
        let tmp = tempfile::tempdir().expect("tmp");
        let (work, _source) = linked_clone(tmp.path());
        assert!(check_remote(&work, "origin").is_err());

        crate::worktree::clone_record::detach_clone_source(&work).expect("detach");
        let own = bare(tmp.path(), "own.git");
        run_git(&work, &["remote", "add", "origin", &url_of(&own)]);
        run_git(&work, &["push", "-q", "-u", "origin", "main"]);
        fs::write(work.join("local.txt"), "after detach\n").expect("write");
        run_git(&work, &["add", "local.txt"]);
        run_git(&work, &["commit", "-q", "-m", "after detach"]);

        assert!(
            check_remote(&work, "origin").is_ok(),
            "detached clone allows pushing to own remote"
        );
        let ready = classify_push_readiness(&work).expect("classify");
        assert!(ready.may_push(), "detached clone may push to own remote");
        push_current_branch_guarded(&work, None, None, None).expect("push to own remote succeeds");

        run_git(
            &work,
            &["remote", "add", "upstream", "https://github.com/acme/app"],
        );
        assert_eq!(
            check_remote(&work, "upstream").expect_err("source still blocked"),
            linked_push_status(&acme()),
            "pushing back to the original GitHub source stays blocked after Detach"
        );
        run_git(
            &work,
            &["remote", "set-url", "origin", "git@github.com:ACME/APP.git"],
        );
        assert_refused(&work);
    }
}
