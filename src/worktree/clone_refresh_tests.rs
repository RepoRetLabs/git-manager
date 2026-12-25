use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::github::{AnonResponse, GitHubError};
use crate::worktree::clone_record::CLONE_JSON_REL;

/// Answers every anonymous GET with one fixed response. No network.
struct FakeAbout(u16, String);

impl FakeAbout {
    fn about(text: &str, stars: u64) -> Self {
        Self(
            200,
            serde_json::json!({ "description": text, "stargazers_count": stars }).to_string(),
        )
    }
}

impl AnonymousLookup for FakeAbout {
    fn get_anonymous(&self, _url: &str) -> Result<AnonResponse, GitHubError> {
        Ok(AnonResponse {
            status: self.0,
            rate_limit_remaining: Some(0),
            body: self.1.clone(),
        })
    }

    fn get_anonymous_no_redirect(&self, url: &str) -> Result<AnonResponse, GitHubError> {
        self.get_anonymous(url)
    }
}

fn acme() -> GithubRepoRef {
    GithubRepoRef {
        owner: "acme".into(),
        name: "app".into(),
    }
}

fn write(dir: &Path, rel: &str, body: &str) {
    let abs = dir.join(rel);
    fs::create_dir_all(abs.parent().expect("parent")).expect("dir");
    fs::write(abs, body).expect("write");
}

/// Commit every file in the worktree, like a user's commit.
fn commit_all(dir: &Path, message: &str) -> git2::Oid {
    let repo = git2::Repository::open(dir).expect("repo");
    let mut index = repo.index().expect("index");
    index
        .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
        .expect("add");
    index.write().expect("write");
    let tree = repo
        .find_tree(index.write_tree().expect("tree"))
        .expect("tree");
    let sig = git2::Signature::now("Tester", "tester@example.test").expect("sig");
    let parents: Vec<git2::Commit<'_>> = repo
        .head()
        .ok()
        .and_then(|head| head.peel_to_commit().ok())
        .into_iter()
        .collect();
    let parents: Vec<&git2::Commit<'_>> = parents.iter().collect();
    repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &parents)
        .expect("commit")
}

fn record(about: &str, stars: u64) -> CloneRecord {
    CloneRecord {
        source: acme(),
        about: Some(about.to_string()),
        stars: Some(stars),
    }
}

/// A source with `keep.txt` and a committed clone.json, and a file://
/// clone of it with a Git identity. Returns (source, clone parent, clone).
fn linked(body: &str) -> (tempfile::TempDir, tempfile::TempDir, PathBuf) {
    let src = tempfile::tempdir().expect("src");
    git2::Repository::init(src.path()).expect("init");
    write(src.path(), "keep.txt", "keep\n");
    write(src.path(), CLONE_JSON_REL, body);
    commit_all(src.path(), "seed");
    let parent = tempfile::tempdir().expect("parent");
    let dest = parent.path().join("app");
    let url = format!("file://{}", src.path().display());
    crate::git::clone_public_anonymous(&url, &dest, None, None).expect("clone");
    let repo = git2::Repository::open(&dest).expect("repo");
    let mut config = repo.config().expect("config");
    config.set_str("user.name", "Clone Tester").expect("name");
    config
        .set_str("user.email", "clone@example.test")
        .expect("email");
    (src, parent, dest)
}

fn upstream_moves(src: &Path, dest: &Path) {
    write(src, "theirs.txt", "theirs\n");
    commit_all(src, "upstream change");
    crate::git::fetch_remote(dest, "origin", None).expect("fetch");
}

fn commit_count(dir: &Path) -> usize {
    let repo = git2::Repository::open(dir).expect("repo");
    let mut walk = repo.revwalk().expect("walk");
    walk.push_head().expect("push");
    walk.count()
}

fn head(dir: &Path) -> (String, usize, Option<CloneRecord>) {
    let repo = git2::Repository::open(dir).expect("repo");
    let commit = repo.head().expect("head").peel_to_commit().expect("commit");
    let tree = commit.tree().expect("tree");
    let record = tree
        .get_path(Path::new(CLONE_JSON_REL))
        .ok()
        .and_then(|entry| {
            let blob = repo.find_blob(entry.id()).ok()?;
            CloneRecord::parse(std::str::from_utf8(blob.content()).ok()?)
        });
    (
        commit.message().unwrap_or_default().to_string(),
        commit.parent_count(),
        record,
    )
}

#[test]
fn unconfirmed_refresh_does_not_touch_source_record() {
    let (src, _parent, dest) = linked(&record("old", 1).body());
    upstream_moves(src.path(), &dest);
    let original_head = git2::Repository::open(&dest)
        .expect("source")
        .head()
        .expect("head")
        .target();
    let original = fs::read(dest.join(CLONE_JSON_REL)).expect("source record");
    pull_and_refresh(&dest, &FakeAbout::about("new", 1)).expect_err("verified preview required");
    assert_eq!(
        git2::Repository::open(&dest)
            .expect("repo")
            .head()
            .expect("head")
            .target(),
        original_head,
        "unconfirmed refresh moved HEAD"
    );
    assert_eq!(
        fs::read(dest.join(CLONE_JSON_REL)).expect("record"),
        original
    );
    assert_eq!(
        crate::worktree::clone_record::read_clone_state(&dest)
            .expect("state")
            .record,
        record("old", 1)
    );
}

#[test]
fn diverged_linked_pull_preserves_commits_and_index() {
    let (src, _parent, dest) = linked(&record("old", 1).body());
    write(&dest, "mine.txt", "mine\n");
    let local = commit_all(&dest, "local");
    upstream_moves(src.path(), &dest);
    let repo = git2::Repository::open(&dest).expect("repo");
    let index = fs::read(repo.path().join("index")).expect("index");
    let result = pull_and_refresh(&dest, &FakeAbout::about("new", 1));
    assert!(
        result.is_err(),
        "diverged Pull rewrote or merged local history"
    );
    assert_eq!(repo.head().expect("head").target(), Some(local));
    assert_eq!(fs::read(repo.path().join("index")).expect("index"), index);
    assert_eq!(
        fs::read_to_string(dest.join("mine.txt")).expect("mine"),
        "mine\n"
    );
}

#[test]
fn diverged_pull_leaves_the_staged_icon_out_of_head() {
    let (src, _parent, dest) = linked(&record("old", 1).body());
    write(&dest, "mine.txt", "mine\n");
    commit_all(&dest, "local change");
    upstream_moves(src.path(), &dest);
    let icon = ".git-mgr/data/icon.svg";
    crate::worktree::mgr_track::flip(&dest).expect("tracking");
    write(&dest, icon, "<svg/>\n");
    crate::git::stage_path(&dest, Path::new(icon)).expect("stage");
    assert!(pull_and_refresh(&dest, &FakeAbout::about("new", 1)).is_err());
    let repo = git2::Repository::open(&dest).expect("repo");
    let tree = repo.head().expect("head").peel_to_tree().expect("tree");
    assert!(
        tree.get_path(Path::new(icon)).is_err(),
        "the original commit lacks the staged icon"
    );
    let staged = repo.index().expect("index").get_path(Path::new(icon), 0);
    assert!(staged.is_some(), "the icon is still staged");
}

#[test]
fn unchanged_about_makes_no_commit() {
    let reordered = "{\"stars\": 7, \"about\": \"same\",\n \"source\": {\"url\": \"https://github.com/acme/app\", \
                     \"name\": \"app\", \"owner\": \"acme\", \"host\": \"github.com\"}, \"version\": 1}\n";
    let (src, _parent, dest) = linked(reordered);
    upstream_moves(src.path(), &dest);
    let before = commit_count(&dest);
    pull_and_refresh(&dest, &FakeAbout::about("same", 7)).expect_err("verified preview required");
    assert_eq!(commit_count(&dest), before, "no unconfirmed source update");
    assert_eq!(
        fs::read_to_string(dest.join(CLONE_JSON_REL)).expect("read"),
        reordered,
        "the file is not rewritten"
    );
}

#[test]
fn unconfirmed_refresh_does_not_update_stars() {
    let (src, _parent, dest) = linked(&record("same", 1).body());
    upstream_moves(src.path(), &dest);
    pull_and_refresh(&dest, &FakeAbout::about("same", 4242))
        .expect_err("verified preview required");
    let state = super::super::clone_record::read_clone_state(&dest).expect("state");
    assert_eq!(state.record.stars, Some(1));
    assert_ne!(head(&dest).0, "upstream change");
}

#[test]
fn fetch_and_pull_and_refresh_holds_lock_through_refresh() {
    let (src, _parent, dest) = linked(&record("old", 1).body());
    write(src.path(), "theirs.txt", "theirs\n");
    commit_all(src.path(), "upstream change");
    let probes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let observed = probes.clone();
    let path = dest.clone();
    super::PULL_SEQUENCE_LOCK_PROBE.with(|probe| {
        *probe.borrow_mut() = Some(Box::new(move |stage| {
            observed.borrow_mut().push((
                stage.to_string(),
                crate::git::test_repair_lock_can_be_acquired(&path),
            ));
        }));
    });
    let result = fetch_and_pull_and_refresh(&dest, "origin", None, &FakeAbout::about("new", 2));
    super::PULL_SEQUENCE_LOCK_PROBE.with(|probe| *probe.borrow_mut() = None);
    assert_eq!(
        *probes.borrow(),
        [("after-fetch".to_string(), false)],
        "exclusive repair lock remains unavailable during fetch before refusal"
    );
    result.expect_err("unverified local transport cannot replace a linked clone");
    assert_eq!(
        super::super::clone_record::read_clone_state(&dest)
            .expect("state")
            .record,
        record("old", 1)
    );
}

#[test]
fn fetch_and_continue_pull_and_refresh_holds_lock_through_refresh() {
    let (src, _parent, dest) = linked(&record("old", 1).body());
    write(src.path(), "theirs.txt", "theirs\n");
    commit_all(src.path(), "upstream change");
    let probes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let observed = probes.clone();
    let path = dest.clone();
    super::PULL_SEQUENCE_LOCK_PROBE.with(|probe| {
        *probe.borrow_mut() = Some(Box::new(move |stage| {
            observed.borrow_mut().push((
                stage.to_string(),
                crate::git::test_repair_lock_can_be_acquired(&path),
            ));
        }));
    });
    let result =
        fetch_and_continue_pull_and_refresh(&dest, "origin", None, &FakeAbout::about("new", 2));
    super::PULL_SEQUENCE_LOCK_PROBE.with(|probe| *probe.borrow_mut() = None);
    assert_eq!(
        *probes.borrow(),
        [("after-fetch".to_string(), false)],
        "exclusive repair lock remains unavailable during fetch before refusal"
    );
    result.expect_err("unverified local transport cannot replace a linked clone");
    assert_eq!(
        super::super::clone_record::read_clone_state(&dest)
            .expect("state")
            .record,
        record("old", 1)
    );
}

#[test]
fn rate_limited_about_skips_the_refresh() {
    let (src, _parent, dest) = linked(&record("old", 1).body());
    upstream_moves(src.path(), &dest);
    let before = commit_count(&dest);
    let limited = FakeAbout(403, "{}".to_string());
    pull_and_refresh(&dest, &limited).expect_err("verified preview required");
    assert_eq!(commit_count(&dest), before, "no unconfirmed update");
    assert_eq!(head(&dest).2, Some(record("old", 1)), "clone.json kept");
}

#[test]
fn dirty_clone_json_is_left_alone() {
    let (src, _parent, dest) = linked(&record("old", 1).body());
    upstream_moves(src.path(), &dest);
    let mine = "{\"mine\": true}\n";
    write(&dest, CLONE_JSON_REL, mine);
    let before = commit_count(&dest);
    pull_and_refresh(&dest, &FakeAbout::about("new", 1)).expect_err("verified preview required");
    assert_eq!(commit_count(&dest), before, "no unconfirmed update");
    assert_eq!(
        fs::read_to_string(dest.join(CLONE_JSON_REL)).expect("read"),
        mine,
        "the edit stays put"
    );
}

#[test]
fn continue_pull_refuses_external_linked_merge_without_preview() {
    let (src, _parent, dest) = linked(&record("old", 1).body());
    write(&dest, "shared.txt", "mine\n");
    commit_all(&dest, "local change");
    write(src.path(), "shared.txt", "theirs\n");
    commit_all(src.path(), "upstream change");
    crate::git::fetch_remote(&dest, "origin", None).expect("fetch");
    let about = FakeAbout::about("new", 1);
    let repo = git2::Repository::open(&dest).expect("repo");
    let branch = repo
        .head()
        .expect("head")
        .shorthand()
        .expect("branch")
        .to_string();
    let upstream = repo
        .find_branch(&branch, git2::BranchType::Local)
        .expect("branch")
        .upstream()
        .expect("upstream")
        .get()
        .target()
        .expect("target");
    let annotated = repo.find_annotated_commit(upstream).expect("annotated");
    repo.merge(&[&annotated], None, None)
        .expect("start external merge");
    assert!(repo.index().expect("index").has_conflicts());
    // The user resolves and commits the external merge.
    let theirs = repo
        .find_commit(
            crate::git::merge_head_oid(&repo)
                .expect("mh")
                .expect("merge head"),
        )
        .expect("theirs");
    write(&dest, "shared.txt", "both\n");
    let mut index = repo.index().expect("index");
    index.add_path(Path::new("shared.txt")).expect("add");
    index.write().expect("write");
    let tree = repo
        .find_tree(index.write_tree().expect("tree"))
        .expect("tree");
    let ours = repo.head().expect("head").peel_to_commit().expect("ours");
    let sig = git2::Signature::now("Tester", "tester@example.test").expect("sig");
    repo.commit(
        Some("HEAD"),
        &sig,
        &sig,
        "resolve",
        &tree,
        &[&ours, &theirs],
    )
    .expect("commit");
    repo.cleanup_state().expect("cleanup");
    let before = commit_count(&dest);
    continue_pull_and_refresh(&dest, &about).expect_err("verified preview required");
    assert_eq!(commit_count(&dest), before, "no commit on top");
    assert_eq!(
        super::super::clone_record::read_clone_state(&dest)
            .expect("state")
            .record,
        record("old", 1)
    );
}
