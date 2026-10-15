use std::path::Path;

use super::*;
use crate::worktree::creation::{run_creation_commit, CREATION_RELS};

const README_REL: &str = CREATION_RELS[0];

fn acme() -> GithubRepoRef {
    GithubRepoRef {
        owner: "acme".into(),
        name: "app".into(),
    }
}

fn record(about: Option<&str>, stars: Option<u64>) -> CloneRecord {
    CloneRecord {
        source: acme(),
        about: about.map(str::to_string),
        stars,
    }
}

fn write(dir: &Path, rel: &str, body: &str) {
    let abs = dir.join(rel);
    fs::create_dir_all(abs.parent().expect("parent")).expect("dir");
    fs::write(abs, body).expect("write");
}

fn app_readme() -> String {
    format!(
        "{}\n\n# Repository icon\n",
        crate::worktree::data::REPO_ICON_README_BANNER_LINE
    )
}

/// A source repository with `keep.txt` and any extra `(rel, body)` files,
/// one commit. Returns the dir and its HEAD.
fn source(extra: &[(&str, &str)]) -> (tempfile::TempDir, git2::Oid) {
    let tmp = tempfile::tempdir().expect("tmp");
    let repo = git2::Repository::init(tmp.path()).expect("init");
    write(tmp.path(), "keep.txt", "keep\n");
    for (rel, body) in extra {
        write(tmp.path(), rel, body);
    }
    let mut index = repo.index().expect("index");
    index
        .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
        .expect("add");
    index.write().expect("write");
    let tree = repo
        .find_tree(index.write_tree().expect("tree"))
        .expect("tree");
    let sig = git2::Signature::now("Source", "source@example.test").expect("sig");
    let head = repo
        .commit(Some("HEAD"), &sig, &sig, "seed", &tree, &[])
        .expect("commit");
    (tmp, head)
}

/// A real anonymous clone of `src` (file://, no network) with a Git
/// identity, like a user's machine.
fn clone_of(src: &Path, identity: bool) -> tempfile::TempDir {
    let parent = tempfile::tempdir().expect("parent");
    let dest = parent.path().join("app");
    let url = format!("file://{}", src.display());
    crate::git::clone_public_anonymous(&url, &dest, None, None).expect("clone");
    let repo = git2::Repository::open(&dest).expect("repo");
    if identity {
        let mut config = repo.config().expect("config");
        config.set_str("user.name", "Clone Tester").expect("name");
        config
            .set_str("user.email", "clone@example.test")
            .expect("email");
    }
    parent
}

fn workdir(parent: &tempfile::TempDir) -> PathBuf {
    parent.path().join("app")
}

/// Commits from HEAD back to the root.
fn commit_count(dir: &Path) -> usize {
    let repo = git2::Repository::open(dir).expect("repo");
    let mut walk = repo.revwalk().expect("walk");
    walk.push_head().expect("push");
    walk.count()
}

/// Paths the HEAD commit changed against its first parent.
fn head_paths(dir: &Path) -> Vec<String> {
    let repo = git2::Repository::open(dir).expect("repo");
    let commit = repo.head().expect("head").peel_to_commit().expect("commit");
    let parent = commit.parent(0).expect("parent").tree().expect("tree");
    let diff = repo
        .diff_tree_to_tree(Some(&parent), Some(&commit.tree().expect("tree")), None)
        .expect("diff");
    let mut paths: Vec<String> = diff
        .deltas()
        .filter_map(|delta| delta.new_file().path().map(|p| p.display().to_string()))
        .collect();
    paths.sort();
    paths
}

fn head_message(dir: &Path) -> String {
    let repo = git2::Repository::open(dir).expect("repo");
    let commit = repo.head().expect("head").peel_to_commit().expect("commit");
    commit.message().unwrap_or_default().to_string()
}

fn committed_record(dir: &Path) -> Option<CloneRecord> {
    let repo = git2::Repository::open(dir).expect("repo");
    let tree = repo.head().ok()?.peel_to_tree().ok()?;
    let entry = tree.get_path(Path::new(CLONE_JSON_REL)).ok()?;
    let blob = repo.find_blob(entry.id()).ok()?;
    CloneRecord::parse(std::str::from_utf8(blob.content()).ok()?)
}

fn tree_is_clean(dir: &Path) -> bool {
    let repo = git2::Repository::open(dir).expect("repo");
    let mut opts = git2::StatusOptions::new();
    opts.include_untracked(true).recurse_untracked_dirs(true);
    let clean = repo.statuses(Some(&mut opts)).expect("status").is_empty();
    clean
}

#[test]
fn clone_json_records_source_about_and_stars() {
    let full = record(Some("A demo app"), Some(42));
    let body = full.body();
    let value: Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["version"], 1, "versioned record");
    assert_eq!(value["source"]["url"], "https://github.com/acme/app");
    assert_eq!(value["source"]["host"], "github.com");
    assert_eq!(value["about"], "A demo app", "About is stored");
    assert_eq!(value["stars"], 42, "stars are stored");
    assert!(body.ends_with("}\n"), "one trailing newline");
    assert_eq!(CloneRecord::parse(&body), Some(full), "round trip");
    let bare = record(None, None);
    assert_eq!(
        CloneRecord::parse(&bare.body()),
        Some(bare),
        "nulls round trip"
    );
    assert_eq!(CloneRecord::parse("{\"version\":2}"), None);
}

#[test]
fn clone_json_written_atomically() {
    let dir = tempfile::tempdir().expect("tmp");
    let dest = clone_json_path(dir.path());
    let body = record(Some("x"), Some(1)).body();
    let failed = write_with(&dest, body.as_bytes(), |file, bytes| {
        file.write_all(&bytes[..bytes.len() / 2])?;
        Err(io::Error::other("disk full"))
    });
    assert!(failed.is_err());
    assert!(
        !dest.exists(),
        "a failed write leaves no clone.json, never a truncated one"
    );
    let left: Vec<_> = fs::read_dir(dest.parent().expect("parent"))
        .expect("dir")
        .collect();
    assert!(left.is_empty(), "the temp file is removed: {left:?}");
    write_clone_json(dir.path(), &record(Some("x"), Some(1))).expect("retry");
    let text = fs::read_to_string(&dest).expect("read");
    assert_eq!(
        CloneRecord::parse(&text),
        Some(record(Some("x"), Some(1))),
        "the retry writes a valid record"
    );
}

#[test]
fn clone_creation_commit_includes_clone_json_once() {
    let (src, source_head) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    write(&dir, README_REL, &app_readme());
    let outcome = record_clone(&dir, &record(Some("A demo app"), Some(7))).expect("record");
    assert!(
        matches!(outcome, Some(MgrCommitOutcome::Committed(_))),
        "{outcome:?}"
    );
    assert_eq!(commit_count(&dir), 2, "exactly one automated commit");
    let repo = git2::Repository::open(&dir).expect("repo");
    let commit = repo.head().expect("head").peel_to_commit().expect("commit");
    assert_eq!(commit.parent_id(0).expect("parent"), source_head);
    assert_eq!(
        head_paths(&dir),
        [README_REL, CLONE_JSON_REL],
        "one creation commit takes clone.json with the README"
    );
    assert!(head_message(&dir).contains(crate::git::GENERATED_BY_TRAILER));
    assert_eq!(
        committed_record(&dir),
        Some(record(Some("A demo app"), Some(7))),
        "the committed record holds source, About and stars"
    );
    assert!(tree_is_clean(&dir), "nothing left dirty");
    assert_eq!(
        run_creation_commit(&dir).expect("again"),
        None,
        "no second creation commit"
    );
}

#[test]
fn clone_json_waits_for_the_creation_commit() {
    let (src, _) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    let outcome = record_clone(&dir, &record(None, None)).expect("record");
    assert_eq!(outcome, None, "no README yet, so nothing commits");
    assert!(
        clone_json_path(&dir).exists(),
        "clone.json is written first"
    );
    assert_eq!(commit_count(&dir), 1);
    write(&dir, README_REL, &app_readme());
    let later = run_creation_commit(&dir).expect("creation");
    assert!(
        matches!(later, Some(MgrCommitOutcome::Committed(_))),
        "{later:?}"
    );
    assert_eq!(
        head_paths(&dir),
        [README_REL, CLONE_JSON_REL],
        "the creation commit picks clone.json up"
    );
    assert_eq!(commit_count(&dir), 2);
}

#[test]
fn clone_of_repo_with_mgr_commits_clone_json_on_top() {
    let (src, source_head) = source(&[(".git-mgr/data/about.json", "{\"about\":\"x\"}\n")]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    let outcome = record_clone(&dir, &record(Some("x"), Some(3))).expect("record");
    assert!(
        matches!(outcome, Some(MgrCommitOutcome::Committed(_))),
        "R8.3 commits clone.json on top: {outcome:?}"
    );
    assert_eq!(commit_count(&dir), 2, "exactly one new commit");
    let repo = git2::Repository::open(&dir).expect("repo");
    let commit = repo.head().expect("head").peel_to_commit().expect("commit");
    assert_eq!(commit.parent_id(0).expect("parent"), source_head);
    assert_eq!(
        head_paths(&dir),
        [CLONE_JSON_REL],
        "its diff is clone.json only"
    );
    let message = head_message(&dir);
    assert!(message.starts_with("chore(git-mgr): record the clone source\n"));
    assert!(message.contains("github.com/acme/app"));
    assert!(message.contains(crate::git::GENERATED_BY_TRAILER));
    assert!(tree_is_clean(&dir), "clone.json is never left dirty");
}

#[test]
fn clone_of_clone_rewrites_clone_json() {
    let theirs = CloneRecord {
        source: GithubRepoRef {
            owner: "upstream".into(),
            name: "orig".into(),
        },
        about: Some("old".into()),
        stars: Some(1),
    };
    let (src, _) = source(&[(CLONE_JSON_REL, &theirs.body())]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    record_clone(&dir, &record(Some("new"), Some(9))).expect("record");
    assert_eq!(
        committed_record(&dir),
        Some(record(Some("new"), Some(9))),
        "this clone's record replaces the source's own"
    );
    assert_eq!(head_paths(&dir), [CLONE_JSON_REL]);
    assert!(tree_is_clean(&dir));
}

#[test]
fn clone_commits_when_about_fetch_rate_limited() {
    struct Limited;
    impl crate::github::AnonymousLookup for Limited {
        fn get_anonymous(
            &self,
            _url: &str,
        ) -> Result<crate::github::AnonResponse, crate::github::GitHubError> {
            Ok(crate::github::AnonResponse {
                status: 403,
                rate_limit_remaining: Some(0),
                body: "{\"message\":\"API rate limit exceeded\"}".into(),
            })
        }
    }
    let (about, stars) = crate::github::anonymous_about(&Limited, &acme());
    assert_eq!(
        (about.clone(), stars),
        (None, None),
        "no About when limited"
    );
    let (src, _) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    write(&dir, README_REL, &app_readme());
    let limited = CloneRecord {
        source: acme(),
        about,
        stars,
    };
    let outcome = record_clone(&dir, &limited).expect("record");
    assert!(
        matches!(outcome, Some(MgrCommitOutcome::Committed(_))),
        "the clone still commits: {outcome:?}"
    );
    assert_eq!(committed_record(&dir), Some(limited));
}

#[test]
fn record_clone_waits_without_identity() {
    let (src, _) = source(&[(".git-mgr/data/about.json", "{}\n")]);
    let parent = clone_of(src.path(), false);
    let dir = workdir(&parent);
    let repo = git2::Repository::open(&dir).expect("repo");
    if repo.signature().is_ok() {
        return; // A global identity on this machine; the wait cannot be shown.
    }
    let outcome = record_clone(&dir, &record(None, None)).expect("record");
    assert_eq!(
        outcome,
        Some(MgrCommitOutcome::Wait(
            crate::git::MgrCommitWait::NoIdentity
        )),
        "no fallback identity (L53)"
    );
    assert!(clone_json_path(&dir).exists(), "kept for the next try");
    assert_eq!(commit_count(&dir), 1);
}

#[test]
fn detach_and_restore_clone_source_commit_cleanly_and_track_divergence() {
    let (src, _) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    write(&dir, README_REL, &app_readme());
    record_clone(&dir, &record(Some("Frozen about"), Some(42))).expect("record");
    run_creation_commit(&dir).expect("creation");
    let repo = git2::Repository::open(&dir).expect("repo");
    repo.remote_set_url("origin", "https://github.com/acme/app.git")
        .expect("set origin");
    assert!(tree_is_clean(&dir));
    assert_eq!(
        read_clone_state(&dir),
        Some(CloneState {
            record: record(Some("Frozen about"), Some(42)),
            linked: true,
        })
    );
    assert!(!clone_history_diverged(&dir));

    let (detached_rec, outcome) = detach_clone_source(&dir).expect("detach");
    assert_eq!(detached_rec, record(Some("Frozen about"), Some(42)));
    assert!(matches!(outcome, MgrCommitOutcome::Committed(_)));
    assert!(
        tree_is_clean(&dir),
        "clone.json is never left dirty after Detach"
    );
    assert_eq!(
        read_clone_state(&dir),
        Some(CloneState {
            record: record(Some("Frozen about"), Some(42)),
            linked: false,
        })
    );
    assert!(
        crate::git::list_remotes(&dir)
            .expect("remotes")
            .iter()
            .all(|r| r.name != "origin"),
        "origin pointing at source is removed on Detach"
    );
    assert!(
        !clone_history_diverged(&dir),
        "automated detach commit does not count as user divergence"
    );

    let (restored_rec, restore_outcome) = restore_clone_source(&dir).expect("restore");
    assert_eq!(restored_rec, record(Some("Frozen about"), Some(42)));
    assert!(matches!(restore_outcome, MgrCommitOutcome::Committed(_)));
    assert!(
        tree_is_clean(&dir),
        "clone.json is never left dirty after Restore Link"
    );
    assert_eq!(
        read_clone_state(&dir),
        Some(CloneState {
            record: record(Some("Frozen about"), Some(42)),
            linked: true,
        })
    );
    let remotes = crate::git::list_remotes(&dir).expect("remotes");
    assert!(
        remotes
            .iter()
            .any(|r| r.name == "origin" && r.url == "https://github.com/acme/app.git"),
        "Restore Link restores origin to the source URL"
    );

    detach_clone_source(&dir).expect("detach again");
    write(&dir, "user.txt", "user work\n");
    let repo = git2::Repository::open(&dir).expect("repo");
    let mut index = repo.index().expect("index");
    index.add_path(Path::new("user.txt")).expect("add");
    index.write().expect("write");
    let tree = repo
        .find_tree(index.write_tree().expect("tree"))
        .expect("tree");
    let sig = repo.signature().expect("sig");
    let parent_commit = repo.head().expect("head").peel_to_commit().expect("parent");
    repo.commit(
        Some("HEAD"),
        &sig,
        &sig,
        "feat: local commit",
        &tree,
        &[&parent_commit],
    )
    .expect("user commit");
    assert!(
        clone_history_diverged(&dir),
        "non-automated local commit after clone marks history diverged"
    );
}
