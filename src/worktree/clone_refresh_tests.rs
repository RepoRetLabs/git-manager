use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::github::{AnonResponse, GitHubError};
use crate::worktree::clone_record::clone_record_message;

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

fn clone_json_clean(dir: &Path) -> bool {
    let repo = git2::Repository::open(dir).expect("repo");
    repo.status_file(Path::new(CLONE_JSON_REL))
        .expect("status")
        .is_empty()
}

#[test]
fn ff_pull_with_new_about_makes_one_commit() {
    let (src, _parent, dest) = linked(&record("old", 1).body());
    upstream_moves(src.path(), &dest);
    let before = commit_count(&dest);
    let (pulled, refresh) = pull_and_refresh(&dest, &FakeAbout::about("new", 1)).expect("pull");
    assert_eq!(pulled, PullResult::FastForward);
    assert!(
        matches!(refresh, RefreshOutcome::Committed(_)),
        "{refresh:?}"
    );
    assert_eq!(
        commit_count(&dest),
        before + 2,
        "upstream commit plus one refresh"
    );
    let (message, _, now) = head(&dest);
    assert_eq!(now, Some(record("new", 1)), "the refresh is committed");
    assert!(message.contains(GENERATED_BY_TRAILER) && message.contains(CLONE_JSON_REL));
    assert!(clone_json_clean(&dest), "no dirty clone.json after the FF");
}

#[test]
fn pull_replays_the_local_commit_above_the_source_commit() {
    let (src, _parent, dest) = linked(&record("old", 1).body());
    write(&dest, "mine.txt", "mine\n");
    commit_all(&dest, "local change");
    upstream_moves(src.path(), &dest);
    let before = commit_count(&dest);
    let (pulled, refresh) = pull_and_refresh(&dest, &FakeAbout::about("new", 1)).expect("pull");
    assert_eq!(pulled, PullResult::FastForward);
    assert!(
        matches!(refresh, RefreshOutcome::Committed(_)),
        "{refresh:?}"
    );
    assert_eq!(
        commit_count(&dest),
        before + 2,
        "upstream commit plus the refresh, no merge"
    );
    let (message, parents, now) = head(&dest);
    assert_eq!(parents, 1, "the refresh sits on the replayed commit");
    assert_eq!(now, Some(record("new", 1)), "the refresh is its own commit");
    let repo = git2::Repository::open(&dest).expect("repo");
    let replayed = repo
        .head()
        .expect("head")
        .peel_to_commit()
        .expect("commit")
        .parent(0)
        .expect("replayed");
    assert_eq!(replayed.summary(), Some("local change"));
    assert_eq!(replayed.parent_count(), 1);
    assert_eq!(
        replayed.parent(0).expect("source").summary(),
        Some("upstream change")
    );
    assert!(message.contains(GENERATED_BY_TRAILER), "{message}");
    assert!(
        clone_json_clean(&dest),
        "no dirty clone.json after the merge"
    );
}

#[test]
fn replay_pull_leaves_the_staged_icon_out_of_head() {
    let (src, _parent, dest) = linked(&record("old", 1).body());
    write(&dest, "mine.txt", "mine\n");
    commit_all(&dest, "local change");
    upstream_moves(src.path(), &dest);
    let icon = ".git-mgr/data/icon.svg";
    write(&dest, icon, "<svg/>\n");
    crate::git::stage_path(&dest, Path::new(icon)).expect("stage");
    let (_, refresh) = pull_and_refresh(&dest, &FakeAbout::about("new", 1)).expect("pull");
    assert!(
        matches!(refresh, RefreshOutcome::Committed(_)),
        "{refresh:?}"
    );
    let repo = git2::Repository::open(&dest).expect("repo");
    let tree = repo.head().expect("head").peel_to_tree().expect("tree");
    assert!(
        tree.get_path(Path::new(icon)).is_err(),
        "the refresh commit lacks the staged icon"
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
    let (_, refresh) = pull_and_refresh(&dest, &FakeAbout::about("same", 7)).expect("pull");
    assert_eq!(
        refresh,
        RefreshOutcome::Unchanged,
        "key order and spacing are no change"
    );
    assert_eq!(commit_count(&dest), before + 1, "only the upstream commit");
    assert_eq!(
        fs::read_to_string(dest.join(CLONE_JSON_REL)).expect("read"),
        reordered,
        "the file is not rewritten"
    );
}

#[test]
fn pull_message_has_no_stars() {
    let (src, _parent, dest) = linked(&record("same", 1).body());
    upstream_moves(src.path(), &dest);
    let (_, refresh) = pull_and_refresh(&dest, &FakeAbout::about("same", 4242)).expect("pull");
    assert!(
        matches!(refresh, RefreshOutcome::Committed(_)),
        "a star change is a change"
    );
    let (message, _, now) = head(&dest);
    assert_eq!(
        now.and_then(|record| record.stars),
        Some(4242),
        "stars stored"
    );
    assert!(
        !message.contains("4242"),
        "stars are left out of the message: {message}"
    );
    assert!(
        !message.to_lowercase().contains("star"),
        "no star wording: {message}"
    );
    assert!(message.contains(GENERATED_BY_TRAILER) && message.contains(CLONE_JSON_REL));
}

#[test]
fn rate_limited_about_skips_the_refresh() {
    let (src, _parent, dest) = linked(&record("old", 1).body());
    upstream_moves(src.path(), &dest);
    let before = commit_count(&dest);
    let limited = FakeAbout(403, "{}".to_string());
    let (pulled, refresh) = pull_and_refresh(&dest, &limited).expect("pull");
    assert_eq!(pulled, PullResult::FastForward, "Pull still runs");
    assert_eq!(refresh, RefreshOutcome::Skipped);
    assert_eq!(commit_count(&dest), before + 1, "no refresh commit");
    assert_eq!(head(&dest).2, Some(record("old", 1)), "clone.json kept");
}

#[test]
fn dirty_clone_json_is_left_alone() {
    let (src, _parent, dest) = linked(&record("old", 1).body());
    upstream_moves(src.path(), &dest);
    let mine = "{\"mine\": true}\n";
    write(&dest, CLONE_JSON_REL, mine);
    let before = commit_count(&dest);
    let (_, refresh) = pull_and_refresh(&dest, &FakeAbout::about("new", 1)).expect("pull");
    assert_eq!(refresh, RefreshOutcome::Skipped, "the user's change wins");
    assert_eq!(commit_count(&dest), before + 1, "no refresh commit");
    assert_eq!(
        fs::read_to_string(dest.join(CLONE_JSON_REL)).expect("read"),
        mine,
        "the edit stays put"
    );
}

#[test]
fn continue_pull_refreshes_after_the_resolution() {
    let (src, _parent, dest) = linked(&record("old", 1).body());
    write(&dest, "shared.txt", "mine\n");
    commit_all(&dest, "local change");
    write(src.path(), "shared.txt", "theirs\n");
    commit_all(src.path(), "upstream change");
    crate::git::fetch_remote(&dest, "origin", None).expect("fetch");
    let about = FakeAbout::about("new", 1);
    let (pulled, refresh) = pull_and_refresh(&dest, &about).expect("pull");
    assert_eq!(pulled, PullResult::Conflicts);
    assert_eq!(refresh, RefreshOutcome::Skipped, "the resolver comes first");
    // The user resolves and commits the merge.
    let repo = git2::Repository::open(&dest).expect("repo");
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
    let (pulled, refresh) = continue_pull_and_refresh(&dest, &about).expect("continue");
    assert_eq!(pulled, ContinuePull::Current);
    assert!(
        matches!(refresh, RefreshOutcome::Committed(_)),
        "silent auto-commit: {refresh:?}"
    );
    assert_eq!(commit_count(&dest), before + 1, "one commit on top");
    assert_eq!(head(&dest).2, Some(record("new", 1)));
}

#[test]
fn refresh_copy_names_the_file_and_purpose() {
    let message = pull_refresh_message(&acme());
    assert_eq!(
        message.subject,
        "chore(git-mgr): refresh the clone data after pull"
    );
    assert!(message
        .purpose
        .contains("byproduct of pulling from github.com/acme/app"));
    assert!(message.purpose.contains(CLONE_JSON_REL));
    assert_ne!(
        message,
        clone_record_message(&acme()),
        "not the clone-time message"
    );
    assert!(fold_note(&acme()).ends_with(&format!("{GENERATED_BY_TRAILER}\n")));
}
